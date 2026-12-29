//! Per-bot drafts and optional local history. Streaming chunks from
//! the native SDK contain the accumulated text, not a delta.
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
};

const MAX_TURNS: usize = 100;
const MAX_BYTES: usize = 2 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TurnState {
    Streaming,
    Complete,
    Stopped,
    Failed,
}

#[derive(Serialize, Deserialize)]
pub struct Turn {
    pub prompt: String,
    pub answer: String,
    pub state: TurnState,
}
#[derive(Default)]
struct Bot {
    path: Option<PathBuf>,
    keep: bool,
    draft: String,
    history: Vec<Turn>,
    stop: Option<async_channel::Sender<()>>,
}
#[derive(Default)]
pub struct AiStore {
    bots: HashMap<String, Bot>,
}

pub struct AiRequest {
    params: nim::ProxyAIModelCallParams,
    stop: async_channel::Receiver<()>,
}

impl AiRequest {
    pub async fn stream(&self) -> nim::Result<nim::AIResponseStream> {
        nim::Client::ai_service()?
            .proxy_ai_model_stream_call(&self.params)
            .await
    }
    pub async fn stopped(&self) {
        let _ = self.stop.recv().await;
    }
}

impl Bot {
    fn save(&self) -> io::Result<()> {
        let path = self
            .path
            .as_ref()
            .ok_or_else(|| io::Error::other("未设置保存目录"))?;
        let mut bytes = Vec::new();
        let mut used = 2;
        for t in self
            .history
            .iter()
            .rev()
            .filter(|t| t.state != TurnState::Streaming)
            .take(MAX_TURNS)
        {
            let record = serde_json::to_vec(t)?;
            used += record.len() + 1;
            if used > MAX_BYTES {
                if bytes.is_empty() {
                    return Err(io::Error::other("单轮内容过长"));
                }
                break;
            }
            bytes.push(record);
        }
        let mut file = tempfile::NamedTempFile::new_in(
            path.parent()
                .ok_or_else(|| io::Error::other("目录不可用"))?,
        )?;
        use io::Write;
        file.write_all(b"[")?;
        for (index, record) in bytes.iter().rev().enumerate() {
            if index != 0 {
                file.write_all(b",")?
            }
            file.write_all(record)?;
        }
        file.write_all(b"]")?;
        file.persist(path)?;
        Ok(())
    }
}
impl AiStore {
    /// Restore once on opening the built-in assistant. Only an explicitly
    /// enabled transcript has a file. The file name scopes app, account and bot.
    pub fn restore(&mut self, dir: &Path, app: &str, account: &str, id: &str) -> io::Result<()> {
        let bot = self.bots.entry(id.to_owned()).or_default();
        if bot.path.is_some() {
            return Ok(());
        }
        let scope = serde_json::to_string(&(account, id))?;
        let path = crate::sdk::account_file(dir, app, &scope, "ai-history");
        match std::fs::File::open(&path) {
            Ok(file) => {
                use io::Read;
                let mut buf = Vec::new();
                file.take((MAX_BYTES + 1) as u64).read_to_end(&mut buf)?;
                if buf.len() > MAX_BYTES {
                    return Err(io::Error::other("记录超过容量限制"));
                }
                let mut turns: Vec<Turn> = serde_json::from_slice(&buf)?;
                turns.retain(|t| t.state != TurnState::Streaming);
                turns.drain(..turns.len().saturating_sub(MAX_TURNS));
                turns.append(&mut bot.history);
                bot.history = turns;
                bot.keep = true;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        bot.path = Some(path);
        Ok(())
    }
    pub fn can_keep(&self, id: &str) -> bool {
        self.bots.get(id).is_some_and(|b| b.path.is_some())
    }
    pub fn keeping(&self, id: &str) -> bool {
        self.bots.get(id).is_some_and(|b| b.keep)
    }
    pub fn set_keep(&mut self, id: &str, on: bool) -> io::Result<()> {
        let bot = self
            .bots
            .get_mut(id)
            .ok_or_else(|| io::Error::other("数字人不存在"))?;
        if bot.keep == on {
            return Ok(());
        }
        if on {
            bot.save()?
        } else if let Some(path) = &bot.path
            && let Err(e) = std::fs::remove_file(path)
            && e.kind() != io::ErrorKind::NotFound
        {
            return Err(e);
        }
        bot.keep = on;
        Ok(())
    }
    pub fn save_turns(&self, id: &str) -> io::Result<()> {
        if let Some(bot) = self.bots.get(id)
            && bot.keep
        {
            bot.save()?
        }
        Ok(())
    }

    pub fn busy(&self, id: &str) -> bool {
        self.bots.get(id).is_some_and(|bot| bot.stop.is_some())
    }
    pub fn draft(&self, id: &str) -> &str {
        self.bots.get(id).map_or("", |bot| &bot.draft)
    }
    pub fn set_draft(&mut self, id: &str, value: String) -> bool {
        if self.draft(id) == value {
            return false;
        }
        self.bots.entry(id.into()).or_default().draft = value;
        true
    }
    pub fn history(&self, id: &str) -> &[Turn] {
        self.bots.get(id).map_or(&[], |bot| bot.history.as_slice())
    }
    pub fn begin(&mut self, id: &str) -> Option<AiRequest> {
        let bot = self.bots.get_mut(id)?;
        let prompt = bot.draft.trim().to_owned();
        if prompt.is_empty() || bot.stop.is_some() {
            return None;
        }
        let mut messages = Vec::new();
        // Bound the model context independently of the visible transcript.
        for turn in bot
            .history
            .iter()
            .rev()
            .filter(|t| t.state == TurnState::Complete && !t.answer.is_empty())
            .take(10)
        {
            for (role, text) in [
                (nim::AIModelRoleType::Assistant, &turn.answer),
                (nim::AIModelRoleType::User, &turn.prompt),
            ] {
                messages.push(nim::AIModelCallMessage {
                    role,
                    msg: text.clone(),
                    r#type: 0,
                });
            }
        }
        messages.reverse();
        bot.draft.clear();
        let (tx, stop) = async_channel::bounded(1);
        bot.stop = Some(tx);
        bot.history.push(Turn {
            prompt: prompt.clone(),
            answer: String::new(),
            state: TurnState::Streaming,
        });
        Some(AiRequest {
            stop,
            params: nim::ProxyAIModelCallParams {
                account_id: id.into(),
                content: nim::AIModelCallContent {
                    msg: prompt,
                    r#type: 0,
                },
                messages: (!messages.is_empty()).then_some(messages),
                ..Default::default()
            },
        })
    }
    pub fn update(&mut self, id: &str, text: String) {
        if let Some(bot) = self.bots.get_mut(id)
            && bot.stop.is_some()
            && let Some(turn) = bot.history.last_mut()
        {
            turn.answer = text;
        }
    }
    pub fn stop(&self, id: &str) {
        if let Some(stop) = self.bots.get(id).and_then(|bot| bot.stop.as_ref()) {
            let _ = stop.try_send(());
        }
    }
    pub fn finish(&mut self, id: &str, state: TurnState) {
        if let Some(bot) = self.bots.get_mut(id)
            && bot.stop.take().is_some()
            && let Some(turn) = bot.history.last_mut()
        {
            turn.state = state;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn archived_turns_are_opt_in_bounded_and_scoped_by_app_user_and_bot() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        let mut ai = AiStore::default();
        ai.restore(dir, "app", "me", "bot").unwrap();
        ai.set_draft("bot", "本次草稿".into());
        ai.save_turns("bot").unwrap();
        assert_eq!(std::fs::read_dir(dir).unwrap().count(), 0);
        for n in 0..=100 {
            ai.set_draft("bot", n.to_string());
            ai.begin("bot").unwrap();
            ai.update("bot", format!("回答 {n}"));
            ai.finish("bot", TurnState::Complete);
        }
        ai.set_keep("bot", true).unwrap();
        ai.set_draft("bot", "尚未完成".into());
        ai.begin("bot").unwrap();
        ai.save_turns("bot").unwrap();
        for (app, user, bot) in [
            ("other", "me", "bot"),
            ("app", "them", "bot"),
            ("app", "me", "other"),
        ] {
            let mut other = AiStore::default();
            other.restore(dir, app, user, bot).unwrap();
            assert!(!other.keeping(bot) && other.history(bot).is_empty());
        }
        let mut next = AiStore::default();
        next.restore(dir, "app", "me", "bot").unwrap();
        next.restore(dir, "app", "me", "bot").unwrap();
        assert_eq!(next.history("bot").len(), 100);
        assert_eq!(next.history("bot")[0].prompt, "1");
        assert_eq!(next.history("bot")[99].answer, "回答 100");
        assert!(next.draft("bot").is_empty());
        next.set_keep("bot", false).unwrap();
        assert_eq!(std::fs::read_dir(dir).unwrap().count(), 0);
    }
    #[test]
    fn history_and_context_are_isolated_per_bot() {
        let mut ai = AiStore::default();
        ai.set_draft("a", "问题".into());
        let first = ai.begin("a").unwrap();
        assert!(first.params.messages.is_none());
        ai.set_draft("a", "第二问".into());
        assert!(ai.begin("a").is_none());
        ai.update("a", "答".into());
        ai.update("a", "答案".into());
        ai.finish("a", TurnState::Complete);
        assert_eq!(ai.draft("a"), "第二问");
        let second = ai.begin("a").unwrap();
        let context = second.params.messages.as_ref().unwrap();
        assert_eq!(
            context.iter().map(|m| m.msg.as_str()).collect::<Vec<_>>(),
            ["问题", "答案"]
        );
        assert_eq!(context[0].role, nim::AIModelRoleType::User);
        assert_eq!(context[1].role, nim::AIModelRoleType::Assistant);
        ai.stop("a");
        assert!(second.stop.try_recv().is_ok());
        ai.finish("a", TurnState::Stopped);
        ai.update("a", "late".into());
        assert!(ai.history("a")[1].answer.is_empty());
        ai.set_draft("b", "另一个问题".into());
        assert!(ai.begin("b").unwrap().params.messages.is_none());
        ai.set_draft("a", "第三问".into());
        assert_eq!(ai.begin("a").unwrap().params.messages.unwrap().len(), 2);
    }
}
