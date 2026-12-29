use super::{ForwardRequest, RootStore, wire};
use crate::model::{ChatMessage, parse_conversation_id};
use nim::{AddCollectionParams, Client, Collection, Message, MessageType};
use serde_json::{Value, json};

const LIMIT: u32 = 20;

pub struct CollectionRow {
    pub source: Collection,
    pub sender: String,
    pub message: Option<ChatMessage>,
    pub text: String,
}

impl CollectionRow {
    pub fn parse(source: Collection) -> Self {
        let data: Value = serde_json::from_str(&source.collection_data).unwrap_or_default();
        let field = |key: &str| data[key].as_str().unwrap_or_default();
        let message = wire::decode(field("message"))
            .or_else(|| {
                // Original Rune collections stored only a summary and the client ID.
                (field("messageType") == "文本" && !field("text").is_empty()).then(|| Message {
                    text: field("text").to_owned(),
                    sender_id: field("senderId").to_owned(),
                    message_client_id: field("messageClientId").to_owned(),
                    ..Default::default()
                })
            })
            .map(|m| ChatMessage::from_sdk(&m));
        let sender = if !field("senderName").is_empty() {
            field("senderName").to_owned()
        } else if let Some(m) = &message {
            m.sender.clone()
        } else {
            field("senderId").to_owned()
        };
        let text = if let Some(m) = &message {
            m.text.clone()
        } else if !field("text").is_empty() {
            field("text").to_owned()
        } else {
            "[暂不支持的收藏消息]".to_owned()
        };
        Self {
            source,
            sender,
            message,
            text,
        }
    }
    pub fn can_forward(&self) -> bool {
        self.message
            .as_ref()
            .is_some_and(|m| match m.source.message_type {
                MessageType::Text => !m.source.text.is_empty(),
                MessageType::Image | MessageType::Video | MessageType::File => m
                    .attachment
                    .as_ref()
                    .is_some_and(|a| crate::sdk::is_nos_url(&a.url)),
                MessageType::Custom | MessageType::Location => m.source.attachment.is_some(),
                _ => false,
            })
    }
}

pub struct Page {
    revision: u64,
    anchor: Option<Collection>,
}

impl Page {
    pub async fn load(&self) -> nim::Result<nim::CollectionListResult> {
        Client::message_service()?
            .get_collection_list_ex_by_option(&nim::CollectionOption {
                anchor_collection: self.anchor.clone(),
                limit: LIMIT,
                direction: nim::QueryDirection::Desc,
                ..Default::default()
            })
            .await
    }
}

#[derive(Default)]
pub struct CollectionStore {
    rows: Vec<CollectionRow>,
    loading: bool,
    more: bool,
    total: usize,
    failed: bool,
    revision: u64,
}

pub enum CollectionChange {
    Add(AddCollectionParams),
    Remove(Collection),
}

impl CollectionChange {
    pub async fn execute(self) -> nim::Result<CollectionUpdate> {
        let service = Client::message_service()?;
        match self {
            Self::Remove(item) => {
                service
                    .remove_collections(std::slice::from_ref(&item))
                    .await?;
                Ok(CollectionUpdate::Removed(item.collection_id))
            }
            Self::Add(params) => Ok(CollectionUpdate::Added(
                service.add_collection(&params).await?,
            )),
        }
    }
}

pub enum CollectionUpdate {
    Added(Collection),
    Removed(String),
}

impl CollectionStore {
    pub fn rows(&self) -> &[CollectionRow] {
        &self.rows
    }
    pub fn loading(&self) -> bool {
        self.loading
    }
    pub fn more(&self) -> bool {
        self.more
    }
    pub fn failed(&self) -> bool {
        self.failed
    }
    pub fn total(&self) -> usize {
        self.total.max(self.rows.len())
    }
    pub fn begin(&mut self, more: bool) -> Option<Page> {
        if self.loading || (more && !self.more) {
            return None;
        }
        let anchor = if more {
            Some(self.rows.last()?.source.clone())
        } else {
            None
        };
        self.loading = true;
        self.failed = false;
        Some(Page {
            revision: self.revision,
            anchor,
        })
    }
    pub fn finish(&mut self, page: Page, result: Option<nim::CollectionListResult>) -> bool {
        self.loading = false;
        if page.revision != self.revision {
            return false;
        }
        let Some(result) = result else {
            self.failed = true;
            self.more = page.anchor.is_some();
            return true;
        };
        if page.anchor.is_none() {
            self.rows.clear();
        }
        let before = self.rows.len();
        let count = result.collection_list.len();
        let mut seen = self
            .rows
            .iter()
            .map(|r| r.source.collection_id.clone())
            .collect::<std::collections::HashSet<_>>();
        self.rows.extend(
            result
                .collection_list
                .into_iter()
                .filter(|c| seen.insert(c.collection_id.clone()))
                .map(CollectionRow::parse),
        );
        self.total = result.total_count as usize;
        self.more = self.rows.len() > before
            && count >= LIMIT as usize
            && (self.total == 0 || self.rows.len() < self.total);
        true
    }
    pub fn get(&self, id: &str) -> Option<&CollectionRow> {
        self.rows.iter().find(|r| r.source.collection_id == id)
    }
    pub fn forward(&self, id: &str) -> Option<ForwardRequest> {
        let row = self.get(id).filter(|r| r.can_forward())?;
        Some(ForwardRequest::Single(Box::new(
            row.message.as_ref()?.source.clone(),
        )))
    }
    pub fn by_message(&self, message: &ChatMessage) -> Option<&Collection> {
        self.rows.iter().map(|r| &r.source).find(|c| {
            c.unique_id.as_deref().is_some_and(|id| {
                !id.is_empty() && (id == message.source.message_server_id || id == message.id)
            })
        })
    }
    pub fn remove(&self, id: &str) -> Option<CollectionChange> {
        Some(CollectionChange::Remove(self.get(id)?.source.clone()))
    }

    pub fn apply(&mut self, change: CollectionUpdate) -> bool {
        self.revision += 1;
        match change {
            CollectionUpdate::Added(item) => {
                let before = self.rows.len();
                self.rows.retain(|row| {
                    let c = &row.source;
                    c.collection_id != item.collection_id
                        && (item.unique_id.is_none() || c.unique_id != item.unique_id)
                });
                if before == self.rows.len() {
                    self.total += 1;
                }
                self.rows.insert(0, CollectionRow::parse(item));
                true
            }
            CollectionUpdate::Removed(id) => {
                self.rows.retain(|c| c.source.collection_id != id);
                self.total = self.total.saturating_sub(1);
                false
            }
        }
    }
}

impl RootStore {
    pub fn favorite_change(&self, message: &ChatMessage) -> CollectionChange {
        if let Some(c) = self.collections.by_message(message) {
            return CollectionChange::Remove(c.clone());
        }
        let m = &message.source;
        let kind =
            parse_conversation_id(&m.conversation_id).map_or(m.conversation_type, |(kind, _)| kind);
        let conversation = self
            .conversations
            .get(&m.conversation_id)
            .map(|r| r.title.as_str())
            .unwrap_or_default();
        let (sender, avatar) = if m.is_self {
            (
                self.settings.profile().name.as_str(),
                self.settings.avatar(),
            )
        } else if let Some(friend) = self.directory.friend(&m.sender_id) {
            (friend.title.as_str(), friend.avatar.as_deref())
        } else {
            (message.sender.as_str(), None)
        };
        let sender = if sender.is_empty() {
            message.sender.as_str()
        } else {
            sender
        };
        let unique = if m.message_server_id.is_empty() || m.message_server_id == "0" {
            &message.id
        } else {
            &m.message_server_id
        };
        CollectionChange::Add(AddCollectionParams {
            collection_type: 1000 + u32::try_from(i32::from(m.message_type)).unwrap_or_default(),
            collection_data: json!({"message":wire::encode(message,kind,None),
                "conversationName":conversation,"senderName":sender,"avatar":avatar})
            .to_string(),
            unique_id: Some(unique.clone()),
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn record(n: usize) -> Collection {
        Collection {
            collection_id:n.to_string(),
            unique_id:Some(format!("client-{n}")),
            collection_data:json!({"messageClientId":format!("client-{n}"),"messageType":"文本","text":format!("旧版{n}"),"senderId":"a"}).to_string(),
            ..Default::default()
        }
    }
    #[test]
    fn paging_handles_duplicate_anchor_retry_and_stale_refresh() {
        let mut s = CollectionStore::default();
        let first = s.begin(false).unwrap();
        assert!(s.begin(false).is_none());
        assert!(s.finish(
            first,
            Some(nim::CollectionListResult {
                total_count: 21,
                collection_list: (0..20).map(record).collect()
            })
        ));
        assert!(s.more());
        let next = s.begin(true).unwrap();
        assert_eq!(next.anchor.as_ref().unwrap().collection_id, "19");
        assert!(s.finish(next, None));
        assert!(s.failed());
        let next = s.begin(true).unwrap();
        assert!(s.finish(
            next,
            Some(nim::CollectionListResult {
                total_count: 21,
                collection_list: vec![record(19), record(20)]
            })
        ));
        assert_eq!(s.rows().len(), 21);
        assert!(s.begin(true).is_none());
        assert_eq!(s.rows()[20].text, "旧版20");
        assert!(s.forward("20").is_some());
        let old = s.begin(false).unwrap();
        s.apply(CollectionUpdate::Removed("20".into()));
        assert!(!s.finish(old, Some(Default::default())));
        assert_eq!(s.total(), 20);
        assert!(s.forward("20").is_none());
        assert!(!s.loading());
    }
    #[test]
    fn collection_uses_server_id_and_never_imports_device_paths() {
        let mut store = RootStore::default();
        let m = ChatMessage::from_sdk(&Message {
            message_client_id: "local-id".into(),
            message_server_id: "895534205652318730".into(),
            message_type: MessageType::Image,
            sender_id: "a".into(),
            sender_name: "甲".into(),
            attachment: Some(nim::MessageAttachment::Image(Box::new(
                nim::MessageImageAttachment {
                    url: "https://img.nosdn.127.net/image".into(),
                    name: "图.png".into(),
                    path: "/private/source".into(),
                    width: 320,
                    height: 180,
                    raw: json!({"path":"/private/file","localPath":"/private/thumb"}).to_string(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        });
        let CollectionChange::Add(params) = store.favorite_change(&m) else {
            panic!()
        };
        assert_eq!(params.collection_type, 1001);
        assert_eq!(params.unique_id.as_deref(), Some("895534205652318730"));
        assert!(!params.collection_data.contains("private"));
        let mut data: Value = serde_json::from_str(&params.collection_data).unwrap();
        let mut wire: Value = serde_json::from_str(data["message"].as_str().unwrap()).unwrap();
        let mut file: Value = serde_json::from_str(wire["10"].as_str().unwrap()).unwrap();
        file["path"] = "/private/other".into();
        wire["10"] = file.to_string().into();
        data["message"] = wire.to_string().into();
        store.collections.apply(CollectionUpdate::Added(Collection {
            collection_data: data.to_string(),
            unique_id: params.unique_id,
            collection_id: "server".into(),
            ..Default::default()
        }));
        assert!(matches!(
            store.favorite_change(&m),
            CollectionChange::Remove(_)
        ));
        let row = store.collections.get("server").unwrap();
        assert_eq!(row.sender, "甲");
        let preview = row.message.as_ref().unwrap().attachment.as_ref().unwrap();
        assert_eq!((preview.width, preview.height), (320, 180));
        assert!(preview.path.is_empty());
        let ForwardRequest::Single(forward) = store.collections.forward("server").unwrap() else {
            panic!()
        };
        assert!(!forward.attachment.unwrap().raw().contains("private"));
        assert_eq!(forward.message_server_id, m.source.message_server_id);
        let broken = CollectionRow::parse(Collection {
            collection_data: "{broken".into(),
            ..Default::default()
        });
        assert!(!broken.can_forward() && !broken.text.contains("broken"));
    }
}
