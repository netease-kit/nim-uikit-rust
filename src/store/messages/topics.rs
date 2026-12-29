//! A bot's parent conversation is the SDK address. Its topic ID is a separate
//! key for drafts, uploads and history. Never serialize a temporary key to NIM.
use super::*;
use crate::store::Language;
use nim::{QueryDirection, Topic, TopicListResult, TopicMessageListResult, TopicRefer};

#[derive(Default, Clone, PartialEq, Eq, Hash, Debug)]
pub(super) enum Scope {
    #[default]
    Linear,
    Index,
    New,
    First(String),
    Real(String),
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(super) struct ChatKey {
    pub chat: String,
    pub scope: Scope,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FirstState {
    Sending,
    Failed,
    AwaitingTopic,
}

pub struct TopicRow {
    pub topic: Topic,
    summary: Summary,
    pub time: u64,
    latest_id: String,
    first: Option<(FirstState, Box<Message>)>,
    pub(super) first_file: Option<PickedFile>,
}
impl TopicRow {
    pub fn title(&self) -> &str {
        self.title_in(Language::default())
    }
    pub fn title_in(&self, language: Language) -> &str {
        if self.topic.topic_name.trim().is_empty() {
            language.text("新会话", "New session")
        } else {
            &self.topic.topic_name
        }
    }
    pub fn summary(&self, language: Language) -> String {
        self.summary.display(language)
    }
    pub fn color(&self) -> u32 {
        let hash = self
            .topic
            .topic_id
            .encode_utf16()
            .fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(i32::from(c)));
        [
            0x337eff, 0x00a870, 0xff7d00, 0xf53f3f, 0x722ed1, 0x14c9c9, 0xf7ba1e,
        ][hash.unsigned_abs() as usize % 7]
    }
    fn set_summary(&mut self, m: &Message) {
        self.summary = Summary::from_message(m);
        self.time = m.create_time;
        self.latest_id.clone_from(&m.message_client_id);
    }
    pub fn first(&self) -> Option<FirstState> {
        self.first.as_ref().map(|p| p.0)
    }
    pub fn unread(&self, read: u64) -> bool {
        self.first.is_none() && read != 0 && self.time > read
    }
    pub fn timestamp(&self) -> u64 {
        if self.time > 0 {
            self.time
        } else {
            self.topic.message_time.max(self.topic.create_time)
        }
    }
}
#[derive(Default)]
enum Summary {
    #[default]
    Empty,
    Text(String),
    Attachment(nim::MessageType, String),
    Recalled,
}
impl Summary {
    fn from_message(m: &Message) -> Self {
        match m.message_type {
            nim::MessageType::Text => Self::Text(
                m.text
                    .chars()
                    .take(30)
                    .collect::<String>()
                    .replace(['\n', '\r'], " "),
            ),
            kind => {
                let name = match m.attachment.as_ref() {
                    Some(nim::MessageAttachment::File(file)) if kind == nim::MessageType::File => {
                        file.name.clone()
                    }
                    _ => String::new(),
                };
                Self::Attachment(kind, name)
            }
        }
    }
    fn display(&self, language: Language) -> String {
        match self {
            Self::Empty => String::new(),
            Self::Text(text) => text.clone(),
            Self::Attachment(kind, name) => {
                let label = topic_label(*kind, language);
                if name.is_empty() {
                    label.into()
                } else {
                    format!("{label} {name}")
                }
            }
            Self::Recalled => language.text("[消息已撤回]", "[Recalled]").into(),
        }
    }
}

fn topic_label(kind: nim::MessageType, language: Language) -> &'static str {
    use nim::MessageType::*;
    match kind {
        Image | Audio | Video | File => language.message_label(kind),
        _ => language.text("[消息]", "[Message]"),
    }
}

fn draft_title(m: &Message, language: Language) -> String {
    match m.message_type {
        nim::MessageType::Text if m.text.is_empty() => {
            language.text("新会话", "New session").into()
        }
        nim::MessageType::Text => m.text.chars().take(20).collect(),
        kind => topic_label(kind, language).into(),
    }
}

#[derive(Default)]
pub struct TopicStore {
    parents: HashMap<String, Index>,
    sequence: u64,
}
#[derive(Default)]
pub struct Index {
    rows: Vec<TopicRow>,
    removed: HashSet<String>,
    invalid_messages: HashSet<String>,
    read_time: u64,
    loading: Option<u64>,
    failed: bool,
    more: bool,
    cursor: (String, u64),
}
impl Index {
    pub fn rows(&self) -> &[TopicRow] {
        &self.rows
    }
    pub fn read_time(&self) -> u64 {
        self.read_time
    }
    pub fn loading(&self) -> bool {
        self.loading.is_some()
    }
    pub fn more(&self) -> bool {
        self.more
    }
    pub fn failed(&self) -> bool {
        self.failed
    }
    pub fn get(&self, id: &str) -> Option<&TopicRow> {
        self.rows.iter().find(|r| r.topic.topic_id == id)
    }
    fn sort(&mut self) {
        self.rows
            .sort_by_key(|r| std::cmp::Reverse(r.topic.create_time))
    }
}

pub struct TopicPage {
    option: nim::TopicListOption,
    revision: u64,
    initial: bool,
    before: HashMap<String, u64>,
}
impl TopicPage {
    pub async fn load(&self) -> nim::Result<TopicListResult> {
        Client::topic_service()?
            .get_topic_list_by_option(&self.option)
            .await
    }
}

pub struct TopicHistory {
    pub topic: Topic,
    revision: u64,
    anchor: Option<Message>,
}
impl TopicHistory {
    pub async fn load(&self) -> nim::Result<TopicMessageListResult> {
        TopicStore::history(&self.topic, self.anchor.clone(), 15).await
    }
    pub fn initial(&self) -> bool {
        self.anchor.is_none()
    }
}

#[derive(Default)]
pub(super) struct TopicPaging {
    anchor: Option<Message>,
    loading: bool,
    end: bool,
    failed: bool,
}
impl TopicStore {
    pub fn index(&self, chat: &str) -> Option<&Index> {
        self.parents.get(chat)
    }
    pub fn was_removed(&self, chat: &str, id: &str) -> bool {
        self.index(chat).is_some_and(|i| i.removed.contains(id))
    }
    pub async fn resolve(reference: &TopicRefer) -> nim::Result<Topic> {
        Client::topic_service()?.get_topic_by_refer(reference).await
    }
    pub fn set_read(&mut self, chat: &str, time: u64) {
        let state = self.parents.entry(chat.to_owned()).or_default();
        state.read_time = state.read_time.max(time);
    }
    pub async fn enter(chat: String, mode: crate::sdk::ConversationMode) -> nim::Result<u64> {
        macro_rules! read {
            ($service:expr) => {{
                let service = $service?;
                let read = service.get_conversation_read_time(&chat).await.unwrap_or(0);
                // Opening the list clears only its parent badge.
                service.clear_unread_count_by_ids(&[chat]).await?;
                Ok(read.max(0) as u64)
            }};
        }
        match mode {
            crate::sdk::ConversationMode::Cloud => read!(Client::conversation_service()),
            _ => read!(Client::local_conversation_service()),
        }
    }
    pub async fn mark_read(chat: String, mode: crate::sdk::ConversationMode) -> nim::Result<u64> {
        let value = match mode {
            crate::sdk::ConversationMode::Cloud => {
                Client::conversation_service()?
                    .mark_conversation_read(&chat)
                    .await?
            }
            _ => {
                Client::local_conversation_service()?
                    .mark_conversation_read(&chat)
                    .await?
            }
        };
        Ok(value.max(0) as u64)
    }
    /// The topic list uses the local thread index. Only opening a topic
    /// should fetch its full, paginated history from the topic service.
    pub fn summary_root(topic: &Topic) -> Option<nim::MessageRefer> {
        let (kind, receiver) = crate::model::parse_conversation_id(&topic.conversation_id)?;
        let (sender, _) = topic.conversation_id.split_once('|')?;
        if kind != nim::ConversationType::P2P
            || topic.topic_id.is_empty()
            || topic.message_client_id.is_empty()
            || topic.message_server_id.is_empty()
        {
            return None;
        }
        Some(nim::MessageRefer {
            sender_id: sender.into(),
            receiver_id: receiver.into(),
            conversation_type: kind,
            conversation_id: topic.conversation_id.clone(),
            message_client_id: topic.message_client_id.clone(),
            message_server_id: topic.message_server_id.clone(),
            create_time: topic.message_time,
        })
    }
    pub async fn local_replies(root: nim::MessageRefer) -> nim::Result<Vec<Message>> {
        Client::message_service()?
            .get_local_thread_message_list(&root)
            .await
            .map(|r| r.reply_list)
    }
    pub fn accept_summary(&mut self, topic: &Topic, replies: &[Message]) {
        let Some(index) = self.parents.get_mut(&topic.conversation_id) else {
            return;
        };
        let Some(row) = index
            .rows
            .iter_mut()
            .find(|r| r.topic.topic_id == topic.topic_id)
        else {
            return;
        };
        if row.first.is_some()
            || row.topic.message_client_id != topic.message_client_id
            || topic.message_client_id.is_empty()
        {
            return;
        }
        let latest = replies
            .iter()
            .filter(|m| {
                m.conversation_id == topic.conversation_id
                    && !m.is_deleted
                    && !m.message_client_id.is_empty()
                    && m.message_client_id != topic.message_client_id
                    && !index.invalid_messages.contains(&m.message_client_id)
                    && m.thread_root
                        .as_ref()
                        .is_some_and(|r| r.message_client_id == topic.message_client_id)
                    && m.topic_refer.as_ref().is_none_or(|r| {
                        r.topic_id == topic.topic_id
                            && (r.conversation_id.is_empty()
                                || r.conversation_id == topic.conversation_id)
                    })
            })
            .max_by_key(|m| m.create_time);
        // A late local lookup must not overwrite an edit received since it began.
        if let Some(m) = latest
            && (m.create_time > row.time || row.latest_id.is_empty())
        {
            row.set_summary(m);
        }
    }
    pub async fn history(
        topic: &Topic,
        anchor_message: Option<Message>,
        limit: u32,
    ) -> nim::Result<TopicMessageListResult> {
        Client::topic_service()?
            .get_topic_message_list(&nim::TopicMessageListOption {
                topic: topic.clone(),
                anchor_message,
                limit,
                direction: QueryDirection::Desc,
                sort_order: nim::SortOrder::Asc,
                ..Default::default()
            })
            .await
    }
    pub fn begin(&mut self, chat: &str, more: bool) -> Option<TopicPage> {
        let state = self.parents.entry(chat.to_owned()).or_default();
        if more && (!state.more || state.loading()) {
            return None;
        }
        self.sequence += 1;
        state.loading = Some(self.sequence);
        state.failed = false;
        let (next_token, anchor_time) = if more {
            state.cursor.clone()
        } else {
            // A failed refresh must retry page one, even if a previous cursor existed.
            state.more = false;
            state.cursor = Default::default();
            Default::default()
        };
        Some(TopicPage {
            option: nim::TopicListOption {
                conversation_id: chat.into(),
                direction: QueryDirection::Desc,
                limit: 15,
                next_token,
                anchor_time,
                ..Default::default()
            },
            initial: !more,
            revision: self.sequence,
            before: state
                .rows
                .iter()
                .filter(|r| r.first.is_none())
                .map(|r| (r.topic.topic_id.clone(), r.topic.update_time))
                .collect(),
        })
    }
    pub async fn rename(topic: Topic, name: String) -> nim::Result<Topic> {
        Client::topic_service()?
            .update_topic(&nim::UpdateTopicParams {
                topic,
                topic_name: Some(name),
                ..Default::default()
            })
            .await
    }
    pub async fn delete(topic: Topic) -> nim::Result<()> {
        Client::topic_service()?
            .remove_topics(&nim::RemoveTopicsParams {
                topic_list: vec![topic],
            })
            .await
    }
    pub(super) fn observe(&mut self, m: &Message) {
        let Some(t) = m.topic_refer.as_ref() else {
            return;
        };
        if !t.conversation_id.is_empty() && t.conversation_id != m.conversation_id {
            return;
        }
        let Some(state) = self.parents.get_mut(&m.conversation_id) else {
            return;
        };
        if state.invalid_messages.contains(&m.message_client_id) {
            return;
        }
        if let Some(row) = state
            .rows
            .iter_mut()
            .find(|r| r.topic.topic_id == t.topic_id)
            && !m.is_deleted
            && !m.message_client_id.is_empty()
            && m.message_client_id != row.topic.message_client_id
            && m.thread_root.as_ref().is_none_or(|root| {
                root.message_client_id != m.message_client_id
                    && (row.topic.message_client_id.is_empty()
                        || root.message_client_id == row.topic.message_client_id)
            })
            && (m.create_time > row.time
                || (m.create_time == row.time
                    && (row.latest_id.is_empty() || m.message_client_id == row.latest_id)))
        {
            row.set_summary(m);
        }
    }
    pub(super) fn invalidate(&mut self, chat: &str, id: &str, recalled: bool) {
        if let Some(index) = self.parents.get_mut(chat) {
            index.invalid_messages.insert(id.into());
            for row in &mut index.rows {
                if row.latest_id == id {
                    if recalled {
                        row.summary = Summary::Recalled;
                    } else {
                        row.summary = Summary::Empty;
                        row.latest_id.clear();
                        row.time = 0;
                    }
                }
            }
        }
    }
    pub(super) fn remove_parents(&mut self, ids: &[String]) {
        self.parents.retain(|id, _| !ids.contains(id));
    }
}
impl MessageStore {
    pub fn topic_mode(&self) -> bool {
        self.scope != Scope::Linear
    }
    pub fn topic_index(&self) -> bool {
        self.scope == Scope::Index
    }
    pub fn topic_id(&self) -> Option<&str> {
        match &self.scope {
            Scope::Real(id) | Scope::First(id) => Some(id),
            _ => None,
        }
    }
    pub fn topic_list(&self) -> Option<&Index> {
        self.topics.index(self.selected()?)
    }
    pub fn current_topic(&self) -> Option<&TopicRow> {
        self.topic_list()?.get(self.topic_id()?)
    }
    pub fn topic_history_failed(&self) -> bool {
        self.topic_paging.failed
    }
    pub fn topic_history_loading(&self) -> bool {
        self.topic_paging.loading
    }
    pub fn open_topics(&mut self, chat: String) {
        self.topics.parents.entry(chat.clone()).or_default();
        self.select_scope(chat, Scope::Index);
    }
    pub fn new_topic(&mut self) {
        if self.topic_mode()
            && let Some(chat) = self.selected.clone()
        {
            self.select_scope(chat, Scope::New)
        }
    }
    pub fn select_topic(&mut self, id: &str) -> bool {
        if !self.topic_mode() {
            return false;
        }
        let Some(row) = self.topic_list().and_then(|s| s.get(id)) else {
            return false;
        };
        let chat = row.topic.conversation_id.clone();
        let scope = if row.first.is_some() {
            Scope::First(id.into())
        } else {
            Scope::Real(id.into())
        };
        self.select_scope(chat, scope);
        true
    }
    pub fn begin_topic_history(&mut self) -> Option<TopicHistory> {
        let row = self.current_topic()?;
        if row.first.is_some() || self.topic_paging.end || self.topic_paging.loading {
            return None;
        }
        let topic = row.topic.clone();
        self.topic_paging.loading = true;
        self.topic_paging.failed = false;
        Some(TopicHistory {
            topic,
            revision: self.revision,
            anchor: self.topic_paging.anchor.clone(),
        })
    }
    pub fn finish_topic_history(
        &mut self,
        page: TopicHistory,
        res: Option<TopicMessageListResult>,
    ) -> bool {
        if page.revision != self.revision || self.topic_id() != Some(&page.topic.topic_id) {
            return false;
        }
        self.topic_paging.loading = false;
        let Some(mut result) = res else {
            self.topic_paging.failed = true;
            return false;
        };
        result.reply_list.retain(|m| self.accepts(m));
        for m in &result.reply_list {
            self.topics.observe(m)
        }
        let anchor = result.anchor_message.or_else(|| {
            result
                .reply_list
                .iter()
                .min_by_key(|m| m.create_time)
                .cloned()
        });
        self.topic_paging.end = !result.has_more
            || anchor.as_ref().is_none_or(|a| {
                page.anchor
                    .as_ref()
                    .is_some_and(|p| p.message_client_id == a.message_client_id)
            });
        self.topic_paging.anchor = anchor;
        self.accept_history(page.revision, result.reply_list)
    }
    pub fn finish_topics(
        &mut self,
        page: TopicPage,
        result: Option<TopicListResult>,
    ) -> Vec<Topic> {
        let chat = page.option.conversation_id;
        let Some(index) = self.topics.parents.get_mut(&chat) else {
            return vec![];
        };
        if index.loading != Some(page.revision) {
            return vec![];
        }
        index.loading = None;
        let Some(result) = result else {
            index.failed = true;
            return vec![];
        };
        let cursor = (result.next_token, result.anchor_time);
        if result
            .topic_list
            .iter()
            .any(|t| t.conversation_id != chat || t.topic_id.is_empty())
            || (result.has_more && result.topic_list.is_empty())
        {
            index.failed = true;
            return vec![];
        }
        index.more = result.has_more
            && !result.topic_list.is_empty()
            && cursor != (page.option.next_token, page.option.anchor_time);
        index.cursor = cursor;
        if page.initial && !result.has_more {
            let live: HashSet<_> = result.topic_list.iter().map(|t| &t.topic_id).collect();
            let gone: Vec<_> = index
                .rows
                .iter()
                .filter(|r| {
                    r.first.is_none()
                        && !live.contains(&r.topic.topic_id)
                        && page.before.get(&r.topic.topic_id) == Some(&r.topic.update_time)
                })
                .map(|r| r.topic.topic_id.clone())
                .collect();
            for id in gone {
                self.remove_topic(&chat, &id);
            }
        }
        let mut summaries = Vec::new();
        for topic in result.topic_list {
            if self.upsert_topic(topic.clone()) {
                summaries.push(topic);
            }
        }
        summaries
    }
    pub fn upsert_topic(&mut self, t: Topic) -> bool {
        let chat = &t.conversation_id;
        let Some(index) = self.topics.parents.get_mut(chat) else {
            return false;
        };
        if t.topic_id.is_empty() || index.removed.contains(&t.topic_id) {
            return false;
        }
        let first = index.rows.iter().position(|r| {
            r.first.is_some()
                && !t.message_client_id.is_empty()
                && r.topic.message_client_id == t.message_client_id
        });
        let pending = first.map(|i| index.rows.remove(i));
        let mut row = if let Some(i) = index
            .rows
            .iter()
            .position(|r| r.topic.topic_id == t.topic_id)
        {
            if index.rows[i].topic.update_time > t.update_time && pending.is_none() {
                return false;
            }
            index.rows.remove(i)
        } else {
            TopicRow {
                topic: Default::default(),
                summary: Summary::Empty,
                time: 0,
                latest_id: String::new(),
                first: None,
                first_file: None,
            }
        };
        row.topic = t.clone();
        if let Some(temp) = pending {
            let from = ChatKey {
                chat: chat.clone(),
                scope: Scope::First(temp.topic.topic_id),
            };
            let to = ChatKey {
                chat: chat.clone(),
                scope: Scope::Real(t.topic_id.clone()),
            };
            if let Some(d) = self.drafts.remove(&from) {
                self.drafts.insert(to.clone(), d);
            }
            if let Some(p) = self.sending.remove(&from) {
                self.sending.insert(to.clone(), p);
            }
            if self.selected.as_ref() == Some(chat) && self.scope == from.scope {
                self.scope = to.scope
            }
            // The temporary preview is the root. Its title remains visible
            // but the real topic preview only shows replies.
        }
        index.rows.push(row);
        index.sort();
        true
    }
    pub fn remove_topic(&mut self, chat: &str, id: &str) -> bool {
        let Some(index) = self.topics.parents.get_mut(chat) else {
            return false;
        };
        index.removed.insert(id.into());
        index.rows.retain(|r| r.topic.topic_id != id);
        for scope in [Scope::First(id.into()), Scope::Real(id.into())] {
            let key = ChatKey {
                chat: chat.into(),
                scope,
            };
            self.drafts.remove(&key);
            self.sending.remove(&key);
        }
        if self.selected() == Some(chat) && self.topic_id() == Some(id) {
            self.composer = Default::default();
            self.open_topics(chat.into());
            return true;
        }
        false
    }
    pub fn observe_topic_message(&mut self, m: &Message) {
        self.topics.observe(m)
    }
    pub(super) fn key(&self) -> Option<ChatKey> {
        Some(ChatKey {
            chat: self.selected.clone()?,
            scope: self.scope.clone(),
        })
    }
    pub(in crate::store) fn in_scope(&self, m: &Message) -> bool {
        match &self.scope {
            Scope::Linear => true,
            Scope::Real(id) => m.topic_refer.as_ref().is_some_and(|t| {
                &t.topic_id == id
                    && (t.conversation_id.is_empty() || t.conversation_id == m.conversation_id)
            }),
            _ => false,
        }
    }
    pub(super) fn stage_first(&mut self, mut m: Message, language: Language) -> Option<Message> {
        let chat = self.selected.clone()?;
        let index = self.topics.parents.get_mut(&chat)?;
        let id = m.message_client_id.clone();
        if id.is_empty() {
            return None;
        }
        m.conversation_id = chat.clone();
        m.is_self = true;
        let topic = Topic {
            conversation_id: chat,
            topic_id: id.clone(),
            topic_name: draft_title(&m, language),
            message_client_id: id.clone(),
            create_time: chrono::Utc::now().timestamp_millis() as u64,
            ..Default::default()
        };
        index.rows.insert(
            0,
            TopicRow {
                topic,
                summary: Summary::from_message(&m),
                time: 0,
                latest_id: id.clone(),
                first: Some((FirstState::Sending, Box::new(m.clone()))),
                first_file: self.composer.temporary_file(),
            },
        );
        self.scope = Scope::First(id);
        Some(m)
    }
    pub(super) fn first_result(&mut self, key: &ChatKey, sent: Option<&Message>, cancelled: bool) {
        let Scope::First(id) = &key.scope else { return };
        if let Some(m) = sent
            && let Some(TopicRefer {
                topic_id,
                create_time,
                ..
            }) = &m.topic_refer
            && !topic_id.is_empty()
            && let Some(temp) = self.topics.index(&key.chat).and_then(|s| s.get(id))
        {
            let t = Topic {
                topic_id: topic_id.clone(),
                create_time: *create_time,
                message_server_id: m.message_server_id.clone(),
                message_time: m.create_time,
                ..temp.topic.clone()
            };
            self.upsert_topic(t);
            return;
        }
        if cancelled {
            self.remove_topic(&key.chat, id);
            return;
        }
        if let Some(row) = self
            .topics
            .parents
            .get_mut(&key.chat)
            .and_then(|s| s.rows.iter_mut().find(|r| r.topic.topic_id == *id))
            && let Some((state, _)) = row.first.as_mut()
        {
            *state = if sent.is_some() {
                FirstState::AwaitingTopic
            } else {
                FirstState::Failed
            }
        }
    }
    pub(super) fn retry_message(&mut self) -> Option<Message> {
        let Scope::First(id) = &self.scope else {
            return None;
        };
        let row = self
            .topics
            .parents
            .get_mut(self.selected.as_ref()?)?
            .rows
            .iter_mut()
            .find(|r| &r.topic.topic_id == id)?;
        let (state, m) = row.first.as_mut()?;
        if *state != FirstState::Failed {
            return None;
        }
        *state = FirstState::Sending;
        Some(*m.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const CHAT: &str = "me|1|robot";
    fn topic(id: &str, time: u64) -> Topic {
        Topic {
            conversation_id: CHAT.into(),
            topic_id: id.into(),
            topic_name: format!("名称 {id}"),
            create_time: time,
            update_time: time,
            ..Default::default()
        }
    }
    fn message(id: &str, key: &str, time: u64) -> Message {
        Message {
            conversation_id: CHAT.into(),
            message_client_id: key.into(),
            create_time: time,
            text: format!("消息 {key}"),
            topic_refer: Some(TopicRefer {
                conversation_id: CHAT.into(),
                topic_id: id.into(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }
    #[test]
    fn local_thread_summary_excludes_roots_and_ignores_stale_replies() {
        let mut s = MessageStore::default();
        s.open_topics(CHAT.into());
        let mut topic = topic("a", 1);
        assert!(TopicStore::summary_root(&topic).is_none());
        topic.message_client_id = "root".into();
        topic.message_server_id = "server".into();
        topic.message_time = 1;
        let root = TopicStore::summary_root(&topic).unwrap();
        assert_eq!(root.sender_id, "me");
        assert_eq!(root.receiver_id, "robot");
        assert_eq!(root.create_time, 1);
        s.upsert_topic(topic.clone());
        s.select_topic("a");
        let reply = |id: &str, time| Message {
            topic_refer: None,
            thread_root: Some(root.clone()),
            ..message("a", id, time)
        };
        let replies = [
            reply("latest", 3),
            reply("older", 2),
            reply("root", 5),
            Message {
                is_deleted: true,
                ..reply("deleted", 6)
            },
            Message {
                thread_root: None,
                ..reply("missing", 7)
            },
            Message {
                conversation_id: "me|1|another".into(),
                ..reply("other", 8)
            },
            Message {
                thread_root: Some(nim::MessageRefer {
                    message_client_id: "different".into(),
                    ..root.clone()
                }),
                ..reply("wrong", 9)
            },
        ];
        s.topics.accept_summary(&topic, &replies);
        let en = Language::English;
        assert_eq!(s.current_topic().unwrap().summary(en), "消息 latest");
        s.observe_topic_message(&Message {
            text: "[图片消息]".into(),
            ..message("a", "latest", 3)
        });
        s.topics.accept_summary(&topic, &replies);
        assert_eq!(s.current_topic().unwrap().summary(en), "[图片消息]");
        s.mark_message_recalled(CHAT, "latest");
        s.topics.accept_summary(&topic, &replies);
        assert_eq!(s.current_topic().unwrap().summary(en), "[Recalled]");
        s.remove_topic(CHAT, "a");
        s.topics.accept_summary(&topic, &replies);
        assert!(s.topic_list().unwrap().get("a").is_none());
    }

    #[test]
    fn topic_preview_limits_count_characters_and_preserve_real_filenames() {
        let mut m = message("b", "one", 1);
        m.text = "好😊".repeat(16);
        assert_eq!(draft_title(&m, Language::Chinese), "好😊".repeat(10));
        assert_eq!(
            Summary::from_message(&m).display(Language::English),
            "好😊".repeat(15)
        );
        m.message_type = nim::MessageType::File;
        m.attachment = Some(nim::MessageAttachment::File(Box::new(
            nim::MessageFileAttachment {
                name: "发送.txt".into(),
                ..Default::default()
            },
        )));
        let summary = Summary::from_message(&m);
        assert_eq!(summary.display(Language::Chinese), "[文件消息] 发送.txt");
        assert_eq!(
            summary.display(Language::English),
            "[File Message] 发送.txt"
        );
        assert_eq!(draft_title(&m, Language::English), "[File Message]");
    }

    #[test]
    fn index_retries_ignore_stale_data_and_removed_rows() {
        let mut store = MessageStore::default();
        store.open_topics(CHAT.into());
        let list = |topics| TopicListResult {
            topic_list: topics,
            next_token: "cursor".into(),
            has_more: true,
            anchor_time: 3,
        };
        let stale = store.topics.begin(CHAT, false).unwrap();
        let page = store.topics.begin(CHAT, false).unwrap();
        store.finish_topics(stale, Some(list(vec![topic("stale", 50)])));
        assert!(store.topic_list().unwrap().loading());
        store.finish_topics(page, Some(list(vec![topic("one", 1), topic("two", 2)])));
        let page = store.topics.begin(CHAT, true).unwrap();
        assert_eq!(page.option.next_token, "cursor");
        store.finish_topics(page, None);
        let refresh = store.topics.begin(CHAT, false).unwrap();
        store.finish_topics(refresh, None);
        let index = store.topic_list().unwrap();
        assert!(index.failed() && !index.more());
        let retry = store.topics.begin(CHAT, false).unwrap();
        assert!(retry.option.next_token.is_empty());
        store.finish_topics(retry, Some(list(vec![])));
        assert!(store.topic_list().unwrap().failed());
        assert_eq!(store.topic_list().unwrap().rows().len(), 2);
        let retry = store.topics.begin(CHAT, false).unwrap();
        store.finish_topics(retry, Some(list(vec![topic("two", 2)])));
        let page = store.topics.begin(CHAT, true).unwrap();
        store.finish_topics(page, None);
        assert!(store.topic_list().unwrap().failed());
        let page = store.topics.begin(CHAT, true).unwrap();
        store.remove_topic(CHAT, "one");
        store.upsert_topic(Topic {
            topic_name: "重命名".into(),
            update_time: 3,
            ..topic("two", 2)
        });
        store.finish_topics(page, Some(list(vec![topic("one", 1), topic("two", 2)])));
        let index = store.topic_list().unwrap();
        assert_eq!(index.rows().len(), 1);
        assert_eq!(index.rows()[0].title(), "重命名");
        assert!(!index.more());
        let page = store.topics.begin(CHAT, false).unwrap();
        store.upsert_topic(topic("created", 7));
        store.finish_topics(page, Some(Default::default()));
        assert_eq!(
            store.topic_list().unwrap().rows()[0].topic.topic_id,
            "created"
        );
    }
    #[test]
    fn separate_history_drafts_uploads_and_unread() {
        let mut s = MessageStore::default();
        s.open_topics(CHAT.into());
        s.upsert_topic(topic("a", 1));
        s.upsert_topic(topic("b", 2));
        s.topics.set_read(CHAT, 2);
        assert!(!s.apply_messages(vec![message("b", "incoming", 6)]));
        assert!(s.rows().is_empty());
        s.select_topic("a");
        s.set_draft("A".into());
        let stale = s.begin_topic_history().unwrap();
        s.pick_attachment("image", "/tmp/test.png".into(), (1, 1));
        let send = s.begin_send().unwrap();
        assert_eq!(s.upload_percent(), Some(0));
        s.select_topic("b");
        assert!(s.draft().is_empty() && s.upload_percent().is_none());
        assert!(s.current_topic().unwrap().unread(2));
        s.set_draft("B".into());
        assert!(!s.finish_send(send, None));
        assert!(!s.finish_topic_history(stale, None));
        let page = s.begin_topic_history().unwrap();
        let m = message("b", "incoming", 6);
        assert!(s.finish_topic_history(
            page,
            Some(TopicMessageListResult {
                reply_list: vec![m.clone(), message("a", "x", 9), message("b", "old", 4)],
                has_more: true,
                anchor_message: Some(message("b", "old", 4))
            })
        ));
        assert_eq!(s.rows().len(), 2);
        assert_eq!(s.rows()[0].id, "old");
        let page = s.begin_topic_history().unwrap();
        assert_eq!(page.anchor.as_ref().unwrap().message_client_id, "old");
        assert!(s.finish_topic_history(
            page,
            Some(TopicMessageListResult {
                reply_list: vec![message("b", "old", 4)],
                has_more: true,
                ..Default::default()
            })
        ));
        assert!(s.begin_topic_history().is_none());
        s.topics.set_read(CHAT, 6);
        assert!(
            !s.current_topic()
                .unwrap()
                .unread(s.topic_list().unwrap().read_time())
        );
        s.mark_message_recalled(CHAT, "incoming");
        s.observe_topic_message(&m);
        assert_eq!(
            s.current_topic().unwrap().summary(Language::Chinese),
            "[消息已撤回]"
        );
        s.select_topic("a");
        assert_eq!(s.draft(), "A");
        assert_eq!(s.picked_filename(), Some("test.png"));
        s.new_topic();
        s.set_draft("不应保存".into());
        s.select_topic("b");
        assert_eq!(s.draft(), "B");
        s.new_topic();
        assert!(s.draft().is_empty());
        s.select_topic("b");
        assert!(s.remove_topic(CHAT, "b"));
        assert!(s.topic_index() && s.draft().is_empty());
    }
    #[test]
    fn first_message_retry_and_out_of_order_callbacks_resolve_only_the_corresponding_draft() {
        let mut s = MessageStore::default();
        s.open_topics(CHAT.into());
        for id in ["first", "second"] {
            s.new_topic();
            s.stage_first(
                Message {
                    message_client_id: id.into(),
                    text: id.into(),
                    ..Default::default()
                },
                Language::Chinese,
            )
            .unwrap();
            let key = s.key().unwrap();
            s.first_result(&key, None, false);
            assert_eq!(s.current_topic().unwrap().first(), Some(FirstState::Failed));
            s.set_draft(format!("next-{id}"));
            assert!(!s.can_send() && s.begin_topic_history().is_none());
        }
        s.select_topic("first");
        let retry = s.prepare_send(true).unwrap().unwrap();
        assert!(s.prepare_send(true).unwrap().is_none());
        s.select_topic("second");
        let retry2 = s.prepare_send(true).unwrap().unwrap();
        s.upsert_topic(Topic {
            message_client_id: "first".into(),
            ..topic("real1", 3)
        });
        assert_eq!(s.topic_id(), Some("second"));
        assert!(!s.finish_send(retry, Some(message("real1", "first", 3))));
        assert!(s.finish_send(retry2, Some(message("real2", "second", 4))));
        assert_eq!(s.topic_id(), Some("real2"));
        assert_eq!(s.rows().len(), 1);
        assert_eq!(s.draft(), "next-second");
        s.upsert_topic(Topic {
            message_client_id: "second".into(),
            ..topic("real2", 4)
        });
        assert_eq!(s.topic_list().unwrap().rows.len(), 2);
        s.select_topic("real1");
        assert_eq!(s.draft(), "next-first");
        assert!(s.can_send());
        s.new_topic();
        s.stage_first(
            Message {
                message_client_id: "third".into(),
                ..Default::default()
            },
            Language::Chinese,
        )
        .unwrap();
        let key = s.key().unwrap();
        s.first_result(&key, None, false);
        let third = s.prepare_send(true).unwrap().unwrap();
        s.remove_topic(CHAT, "third");
        assert!(!s.finish_send(third, None));
        assert_eq!(s.topic_list().unwrap().rows.len(), 2);
    }
}
