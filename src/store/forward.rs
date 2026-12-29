//! Electron uses a type-101 custom attachment plus a UTF-8, line-delimited
//! transcript. Serialize only shared fields, never local extensions or paths.
use super::{RootStore, Selection};
use crate::model::{AttachmentPreview, message_type_name, parse_conversation_id};
use md5::{Digest, Md5};
use nim::{Client, Message, MessageSendingState, MessageType};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::Write;

const MAX_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MergeCard {
    pub session_id: String,
    pub session_name: String,
    pub abstracts: Vec<Abstract>,
    pub depth: u32,
    pub url: String,
    pub md5: String,
}
impl Default for MergeCard {
    fn default() -> Self {
        Self {
            session_id: String::new(),
            session_name: String::new(),
            abstracts: vec![],
            depth: 1,
            url: String::new(),
            md5: String::new(),
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Abstract {
    pub sender_nick: String,
    pub content: String,
    pub user_acc_id: String,
}

pub struct TranscriptLine {
    pub attachment: Option<crate::model::AttachmentPreview>,
    pub sender: String,
    pub name: String,
    pub avatar: String,
    pub text: String,
    pub time: u64,
    pub nested: Option<MergeCard>,
}

impl MergeCard {
    pub fn from_message(message: &Message) -> Option<Self> {
        if message.message_type != MessageType::Custom {
            return None;
        }
        message
            .attachment
            .as_ref()
            .and_then(|a| Self::parse(a.raw()))
            .or_else(|| Self::parse(&message.text))
    }
    pub fn parse(raw: &str) -> Option<Self> {
        let mut value: Value = serde_json::from_str(raw).ok()?;
        if value["type"] != 101 {
            return None;
        }
        let mut card: Self = serde_json::from_value(value.get_mut("data")?.take()).ok()?;
        card.abstracts.truncate(3);
        Some(card)
    }
    pub fn title(&self) -> String {
        let name = if self.session_name.is_empty() {
            &self.session_id
        } else {
            &self.session_name
        };
        if name.is_empty() {
            "聊天记录".into()
        } else {
            format!("{name} 的消息")
        }
    }
    pub fn download(&self) -> Result<Vec<TranscriptLine>, String> {
        let bytes = crate::sdk::download_nos(&self.url, MAX_BYTES)?;
        self.decode(&bytes)
    }
    fn decode(&self, bytes: &[u8]) -> Result<Vec<TranscriptLine>, String> {
        if !self.md5.is_empty()
            && !self
                .md5
                .eq_ignore_ascii_case(&format!("{:x}", Md5::digest(bytes)))
        {
            return Err("聊天记录校验失败".into());
        }
        let invalid = "聊天记录格式错误";
        let mut lines = std::str::from_utf8(bytes)
            .map_err(|_| invalid)?
            .lines()
            .filter(|l| !l.is_empty());
        let header: Value =
            serde_json::from_str(lines.next().ok_or(invalid)?).map_err(|_| invalid)?;
        let count = header["message_count"]
            .as_u64()
            .filter(|n| (1..=100).contains(n))
            .ok_or(invalid)?;
        let mut items = vec![];
        for line in lines {
            if items.len() >= count as usize {
                return Err(invalid.into());
            }
            let message = super::wire::decode(line).ok_or(invalid)?;
            let ext: Value =
                serde_json::from_str(message.server_extension.as_deref().unwrap_or(""))
                    .unwrap_or_default();
            let sender = message.sender_id.clone();
            let name = ext["mergedMessageNickKey"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(&sender)
                .to_owned();
            let avatar = ext["mergedMessageAvatarKey"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            let time = message.create_time;
            let nested = Self::from_message(&message);
            let attachment = AttachmentPreview::from_message(&message);
            let text = if let Some(card) = &nested {
                card.title()
            } else if !message.text.is_empty() {
                message.text
            } else {
                format!("[{}]", message_type_name(message.message_type))
            };
            items.push(TranscriptLine {
                attachment,
                sender,
                name,
                avatar,
                time,
                text,
                nested,
            });
        }
        if count as usize != items.len() {
            return Err(invalid.into());
        }
        Ok(items)
    }
}

pub enum ForwardRequest {
    Single(Box<Message>),
    Individual(Vec<Message>),
    Merge { card: MergeCard, content: String },
}

fn check_count(selection: &Selection, individual: bool) -> Result<(), String> {
    if individual && selection.len() > 10 {
        return Err("逐条转发限制10条消息".into());
    }
    if selection.len() > 100 {
        return Err("合并转发限制100条消息".into());
    }
    Ok(())
}
fn forwardable(m: &Message, individual: bool) -> bool {
    m.sending_state != Some(MessageSendingState::Failed)
        && matches!(m.message_status.error_code, 0 | 200)
        && if individual {
            !matches!(m.message_type, MessageType::Audio | MessageType::Call)
        } else {
            MergeCard::from_message(m).is_none_or(|inner| inner.depth < 3)
        }
}

impl RootStore {
    pub fn forward_selection(&mut self, individual: bool) -> Result<Selection, String> {
        let selection = self.messages.selection()?;
        check_count(&selection, individual)?;
        let invalid: Vec<_> = selection
            .resolve(&self.messages)?
            .into_iter()
            .filter(|m| !forwardable(&m.source, individual))
            .map(|m| m.id.clone())
            .collect();
        if !invalid.is_empty() {
            for id in invalid {
                self.messages.toggle_selected(&id);
            }
            return Err("存在不可转发的消息体".into());
        }
        Ok(selection)
    }
    pub fn individual_forward(&self, selection: &Selection) -> Result<ForwardRequest, String> {
        check_count(selection, true)?;
        let rows = selection.resolve(&self.messages)?;
        if rows.iter().any(|m| !forwardable(&m.source, true)) {
            return Err("存在不可转发的消息体".into());
        }
        Ok(ForwardRequest::Individual(
            rows.into_iter().map(|m| m.source.clone()).collect(),
        ))
    }

    pub fn merged_forward(&self, selection: &Selection) -> Result<ForwardRequest, String> {
        check_count(selection, false)?;
        let rows = selection.resolve(&self.messages)?;
        let id = self.messages.selected().ok_or("会话不存在")?;
        let (kind, target) = parse_conversation_id(id).ok_or("会话类型无效")?;
        let session = self
            .directory
            .rows()
            .iter()
            .find(|row| row.id == target && row.conversation_id(self.account()) == id);
        let session_name = session
            .map(|row| row.nickname.as_ref().unwrap_or(&row.title).clone())
            .or_else(|| self.conversations.get(id).map(|row| row.title.clone()))
            .unwrap_or_else(|| target.into());
        let mut card = MergeCard {
            session_id: target.into(),
            session_name,
            ..Default::default()
        };
        let mut content=json!({"version":1,"terminal":"web","sdk_version":"10.11.20-beta.5535","app_version":env!("CARGO_PKG_VERSION"),"message_count":rows.len()}).to_string();
        for row in rows {
            let m = &row.source;
            if m.sending_state == Some(MessageSendingState::Failed)
                || !matches!(m.message_status.error_code, 0 | 200)
            {
                return Err("发送失败的消息不能合并转发".into());
            }
            let nested = MergeCard::from_message(m);
            if let Some(inner) = &nested {
                if inner.depth >= 3 {
                    return Err("合并转发层级不能超过3层".into());
                }
                card.depth = card.depth.max(inner.depth + 1);
            }
            let friend = self.directory.friend(&m.sender_id);
            let (name, avatar) = if m.sender_id == self.account() {
                (
                    self.settings.profile().name.as_str(),
                    self.settings.avatar(),
                )
            } else {
                (
                    friend
                        .and_then(|f| f.nickname.as_deref())
                        .unwrap_or(&m.sender_name),
                    friend.and_then(|f| f.avatar.as_deref()),
                )
            };
            let nick = if name.is_empty() { &row.sender } else { name };
            if card.abstracts.len() < 3 {
                let preview = if nested.is_some() {
                    "[聊天记录]"
                } else {
                    &row.text
                };
                card.abstracts.push(Abstract {
                    sender_nick: nick.into(),
                    content: preview.chars().take(120).collect(),
                    user_acc_id: m.sender_id.clone(),
                });
            }
            content.push('\n');
            content.push_str(&super::wire::encode(
                row,
                kind,
                Some((nick, avatar.unwrap_or_default())),
            ));
            if content.len() as u64 > MAX_BYTES {
                return Err("合并转发文件过大".into());
            }
        }
        card.md5 = format!("{:x}", Md5::digest(content.as_bytes()));
        Ok(ForwardRequest::Merge { card, content })
    }
}

pub struct ForwardResult {
    pub sent: Vec<Message>,
    pub failures: Vec<(String, usize, String)>,
}
impl ForwardRequest {
    // Upload the transcript once. Create fresh client message IDs for each destination.
    pub async fn send(self, ids: Vec<String>, comment: String) -> Result<ForwardResult, String> {
        let mut originals = Vec::new();
        let mut merged = None;
        match self {
            Self::Single(message) => originals.push(*message),
            Self::Individual(messages) => originals = messages,
            Self::Merge { mut card, content } => {
                let mut file = tempfile::Builder::new()
                    .prefix("mergedMsgs")
                    .suffix(".txt")
                    .tempfile()
                    .map_err(|_| "无法创建临时文件")?;
                file.write_all(content.as_bytes())
                    .map_err(|_| "无法写入聊天记录")?;
                let service = Client::storage_service().map_err(|e| e.to_string())?;
                let task = service
                    .create_upload_file_task(&nim::UploadFileParams {
                        file_path: file.path().to_string_lossy().into_owned(),
                        scene_name: "nim_default_im".into(),
                    })
                    .map_err(|e| e.to_string())?;
                card.url = service
                    .upload_file(&task, None)
                    .await
                    .map_err(|e| format!("上传聊天记录失败：{e}"))?;
                drop(file);
                merged = Some(json!({"type":101,"data":card}).to_string());
            }
        }
        let service = Client::message_service().map_err(|e| e.to_string())?;
        let mut result = ForwardResult {
            sent: Vec::new(),
            failures: Vec::new(),
        };
        let mut seen = std::collections::HashSet::new();
        for id in ids {
            if !seen.insert(id.clone()) {
                continue;
            }
            let messages = originals
                .iter()
                .map(Message::forward)
                .chain(
                    merged
                        .iter()
                        .map(|card| Message::custom("[聊天记录]", card)),
                )
                .chain(
                    (!comment.is_empty())
                        .then_some(&comment)
                        .into_iter()
                        .map(|text| Message::text(text)),
                );
            for (index, prepared) in messages.enumerate() {
                let send = async {
                    let message = prepared?;
                    service
                        .send_message(&message, &id, &super::messages::send_params(), None)
                        .await
                }
                .await;
                match send {
                    Ok(sent) => result.sent.push(sent.message),
                    Err(e) => {
                        result.failures.push((id, index, e.to_string()));
                        break;
                    }
                }
            }
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const CHAT: &str = "bob|1|alice";
    fn sample(i: usize) -> Message {
        Message {
            message_client_id: format!("msg-{i}"),
            message_server_id: (i + 1).to_string(),
            conversation_id: CHAT.into(),
            sender_id: "alice".into(),
            receiver_id: "bob".into(),
            sender_name: "爱丽丝".into(),
            message_type: MessageType::Text,
            create_time: 1_720_000_000_000 + i as u64,
            text: format!("消息 {i}\n第二行"),
            local_extension: Some("local-only".into()),
            server_extension: Some(
                r#"{"yxReplyMsg":"reply-only","yxAitMsg":"mention-only","shared":42}"#.into(),
            ),
            thread_reply: Some(nim::MessageRefer {
                message_client_id: "ref-only".into(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }
    fn selected(count: usize) -> RootStore {
        let mut app = RootStore::default();
        app.messages.select(CHAT.into());
        app.messages
            .apply_messages((0..count).rev().map(sample).collect());
        app.messages.begin_selection("msg-0");
        for i in (1..count).rev() {
            app.messages.toggle_selected(&format!("msg-{i}"));
        }
        app
    }

    #[test]
    fn transcript_integrity_order_and_private_fields() {
        let app = selected(100);
        let selection = app.messages.selection().unwrap();
        let ForwardRequest::Merge { card, content } = app.merged_forward(&selection).unwrap()
        else {
            panic!()
        };
        assert_eq!(card.session_id, "alice");
        assert_eq!(card.abstracts.len(), 3);
        assert_eq!(card.abstracts[0].content, "消息 0\n第二行");
        assert!(!content.contains("-only"));
        let rows = card.decode(content.as_bytes()).unwrap();
        assert_eq!(rows.len(), 100);
        assert_eq!(rows[99].text, "消息 99\n第二行");
        assert_eq!(rows[0].name, "爱丽丝");
        assert!(
            card.decode(content.replace("消息", "改动").as_bytes())
                .is_err()
        );
        assert!(
            MergeCard::default()
                .decode(br#"{"message_count":1}"#)
                .is_err()
        );
        assert!(
            MergeCard::default()
                .decode(br#"{"message_count":101}"#)
                .is_err()
        );
    }

    #[test]
    fn forwarded_media_retains_dimensions_without_local_paths() {
        let mut app = selected(1);
        app.messages.apply_messages(vec![Message {
            message_type: MessageType::Image,
            text: String::new(),
            attachment: Some(nim::MessageAttachment::Image(Box::new(
                nim::MessageImageAttachment {
                    name: "示例.png".into(),
                    width: 320,
                    height: 180,
                    size: 1234,
                    path: "/private/示例.png".into(),
                    url: "https://img.nosdn.127.net/photo.png".into(),
                    raw: r#"{"path":"/private/a","thumbPath":"/private/b","ext":"png"}"#.into(),
                    ..Default::default()
                },
            ))),
            ..sample(0)
        }]);
        let ForwardRequest::Merge { card, content } = app
            .merged_forward(&app.messages.selection().unwrap())
            .unwrap()
        else {
            panic!()
        };
        assert!(!content.contains("/private"));
        let transcript = card.decode(content.as_bytes()).unwrap();
        let file = transcript[0].attachment.as_ref().unwrap();
        assert!(file.path.is_empty());
        assert_eq!(file.name, "示例.png");
        assert_eq!((file.width, file.height, file.size), (320, 180, 1234));
    }

    #[test]
    fn individual_order_limits_and_filtering() {
        let mut app = selected(11);
        assert_eq!(
            app.forward_selection(true).unwrap_err(),
            "逐条转发限制10条消息"
        );
        app.messages.toggle_selected("msg-10");
        let selection = app.forward_selection(true).unwrap();
        let ForwardRequest::Individual(originals) = app.individual_forward(&selection).unwrap()
        else {
            panic!()
        };
        assert_eq!(originals.len(), 10);
        assert!(
            originals
                .windows(2)
                .all(|p| p[0].create_time < p[1].create_time)
        );
        app.messages.apply_messages(vec![
            Message {
                sending_state: Some(MessageSendingState::Failed),
                ..sample(1)
            },
            Message {
                message_type: MessageType::Call,
                ..sample(2)
            },
            Message {
                message_type: MessageType::Audio,
                ..sample(3)
            },
        ]);
        assert!(app.individual_forward(&selection).is_err());
        assert_eq!(
            app.forward_selection(true).unwrap_err(),
            "存在不可转发的消息体"
        );
        assert_eq!(app.forward_selection(true).unwrap().len(), 7);
        assert!(!app.messages.checked("msg-1"));
        app.messages.apply_messages(vec![Message {
            message_type: MessageType::Custom,
            attachment: Some(nim::MessageAttachment::Custom(
                json!({"type":101,"data":{"depth":3,"sessionName":"原群聊"}}).to_string(),
            )),
            ..sample(4)
        }]);
        assert!(app.forward_selection(false).is_err());
        assert!(!app.messages.checked("msg-4"));
        assert_eq!(app.forward_selection(false).unwrap().len(), 6);
    }

    #[test]
    fn selection_limits_and_invalidations() {
        let mut app = selected(101);
        let selection = app.messages.selection().unwrap();
        assert!(app.merged_forward(&selection).is_err());
        assert!(selection.deletion(&app.messages).is_err());
        let mut other = selected(50);
        let batch = other.messages.selection().unwrap();
        assert_eq!(batch.deletion(&other.messages).unwrap().len(), 50);
        other.messages.mark_message_recalled(CHAT, "msg-3");
        assert!(batch.deletion(&other.messages).is_err());
        assert_eq!(other.messages.selection().unwrap().len(), 49);
        other.messages.delete(CHAT, "msg-4");
        assert_eq!(other.messages.selection().unwrap().len(), 48);
        other.messages.select("bob|1|charlie".into());
        assert!(batch.resolve(&other.messages).is_err() && !other.messages.selecting());
        app.messages.clear_through(CHAT, sample(99).create_time);
        let remaining = app.messages.selection().unwrap();
        assert_eq!(remaining.len(), 1);
        remaining.complete_deletion(&mut app.messages);
        assert!(app.messages.rows().is_empty() && !app.messages.selecting());
    }

    #[test]
    fn depth_and_failed_sends_are_checked_again_at_confirmation() {
        let mut app = selected(1);
        let selection = app.messages.selection().unwrap();
        for depth in [2, 3] {
            app.messages.apply_messages(vec![Message {
                message_type: MessageType::Custom,
                attachment: Some(nim::MessageAttachment::Custom(
                    json!({"type":101,"data":{"depth":depth,"sessionName":"原群聊"}}).to_string(),
                )),
                ..sample(0)
            }]);
            let request = app.merged_forward(&selection);
            if depth == 2 {
                let ForwardRequest::Merge { card, content } = request.unwrap() else {
                    panic!()
                };
                assert_eq!(card.depth, 3);
                assert_eq!(
                    card.decode(content.as_bytes()).unwrap()[0]
                        .nested
                        .as_ref()
                        .unwrap()
                        .depth,
                    2
                );
            } else {
                assert!(request.is_err());
            }
        }
        app.messages.apply_messages(vec![Message {
            sending_state: Some(MessageSendingState::Failed),
            ..sample(0)
        }]);
        assert!(app.merged_forward(&selection).is_err());
    }

    #[test]
    #[ignore = "requires a local node-nim installation, no login"]
    fn electron_converter_roundtrip() {
        let app = selected(2);
        let ForwardRequest::Merge { content, .. } = app
            .merged_forward(&app.messages.selection().unwrap())
            .unwrap()
        else {
            panic!()
        };
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("rune.txt"), content).unwrap();
        let super::super::CollectionChange::Add(params) =
            app.favorite_change(&app.messages.rows()[0])
        else {
            panic!()
        };
        std::fs::write(
            dir.path().join("rune-favorite.json"),
            params.collection_data,
        )
        .unwrap();
        let result = std::process::Command::new("node")
            .current_dir(
                std::env::var_os("NIM_ELECTRON_DIR")
                    .unwrap_or_else(|| "../im-kit-electron-ui".into()),
            )
            .args(["-e", include_str!("../../scripts/check-merge.cjs")])
            .arg(dir.path())
            .status()
            .unwrap();
        assert!(result.success());
        let collection = super::super::collections::CollectionRow::parse(nim::Collection {
            collection_data: std::fs::read_to_string(dir.path().join("electron-favorite.json"))
                .unwrap(),
            ..Default::default()
        });
        assert!(collection.can_forward());
        assert_eq!(collection.sender, "爱丽丝");
        assert_eq!(collection.text, "消息 0\n第二行");
        assert_eq!(
            collection.message.unwrap().source.message_client_id,
            "msg-0"
        );
        let bytes = std::fs::read(dir.path().join("electron.txt")).unwrap();
        let messages = MergeCard::default().decode(&bytes).unwrap();
        assert_eq!(messages[1].text, "消息 1\n第二行");
        assert_eq!(messages[0].sender, "alice");
        assert_eq!(messages[0].name, "爱丽丝");
        assert_eq!(messages[0].time, 1_720_000_000_000);
    }
}
