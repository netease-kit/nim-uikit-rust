//! Conversation and message callbacks can arrive in either order. Index mentions
//! by message identity, independently of the last message shown in the row.
use super::*;
use crate::model::mentions_account;
use futures_util::{StreamExt, stream};

#[derive(Default)]
pub(super) struct Indicators {
    mentions: HashMap<String, HashMap<String, u64>>,
    read: HashMap<String, u64>,
    peer: HashMap<String, u64>,
    requested: HashMap<String, u64>,
}

impl Indicators {
    pub(super) fn apply(&mut self, row: &ConversationRow) {
        if row.read_through > 0 {
            self.clear(&row.id, row.read_through);
        }
        if row.unread == 0 {
            self.clear(&row.id, row.last_time);
        } else if let Some(id) = &row.last_mention {
            self.add(&row.id, id, row.last_time);
        }
    }
    fn add(&mut self, chat: &str, id: &str, time: u64) {
        if time > self.read.get(chat).copied().unwrap_or(0) {
            self.mentions
                .entry(chat.to_owned())
                .or_default()
                .insert(id.to_owned(), time);
        }
    }
    pub(super) fn mark_read(&mut self, chat: &str, last: u64) {
        let time = self
            .mentions
            .get(chat)
            .and_then(|list| list.values().max())
            .copied()
            .unwrap_or(0);
        self.clear(chat, time.max(last));
    }
    pub(super) fn delete(&mut self, ids: &[String]) {
        for id in ids {
            self.mentions.remove(id);
            self.read.remove(id);
            self.peer.remove(id);
            self.requested.remove(id);
        }
    }
    fn clear(&mut self, chat: &str, time: u64) {
        if time == 0 {
            return;
        }
        let through = self.read.entry(chat.to_owned()).or_default();
        *through = (*through).max(time);
        if let Some(list) = self.mentions.get_mut(chat) {
            list.retain(|_, t| *t > *through);
        }
    }
}

impl ConversationStore {
    pub fn mentioned(&self, chat: &str) -> bool {
        self.indicators
            .mentions
            .get(chat)
            .is_some_and(|list| !list.is_empty())
    }
    pub(in crate::store) fn receive_mentions(
        &mut self,
        account: &str,
        selected: Option<&str>,
        messages: &[nim::Message],
        modified: bool,
    ) {
        for m in messages {
            let chat = &m.conversation_id;
            if m.is_self
                || m.sender_id == account
                || chat.is_empty()
                || m.message_client_id.is_empty()
                || !matches!(
                    m.conversation_type,
                    ConversationType::Team | ConversationType::SuperTeam
                )
            {
                continue;
            }
            if m.is_deleted || !mentions_account(m.server_extension.as_deref(), account) {
                if modified || m.is_deleted {
                    self.forget_mention(chat, &m.message_client_id);
                }
            } else if selected != Some(chat)
                && (!modified || self.get(chat).is_some_and(|r| r.unread > 0))
            {
                self.indicators
                    .add(chat, &m.message_client_id, m.create_time);
            }
        }
    }
    pub(in crate::store) fn forget_mention(&mut self, chat: &str, id: &str) {
        if let Some(list) = self.indicators.mentions.get_mut(chat) {
            list.remove(id);
        }
    }
    pub(in crate::store) fn clear_mentions(&mut self, chat: &str, time: u64) {
        self.indicators.clear(chat, time);
    }
    pub fn peer_read_time(&self, chat: &str) -> u64 {
        self.indicators.peer.get(chat).copied().unwrap_or(0)
    }
    pub(in crate::store) fn peer_read(&mut self, chat: &str, time: u64) {
        let value = self.indicators.peer.entry(chat.to_owned()).or_default();
        *value = (*value).max(time);
    }
    pub fn receipt_requests(&mut self) -> Vec<(String, u64)> {
        let mut requests = Vec::new();
        for row in &self.rows {
            if row.outgoing_receipt
                && row.last_time > self.peer_read_time(&row.id)
                && self.indicators.requested.get(&row.id) != Some(&row.last_time)
            {
                self.indicators
                    .requested
                    .insert(row.id.clone(), row.last_time);
                requests.push((row.id.clone(), row.last_time));
            }
        }
        requests
    }
    pub async fn load_receipts(requests: Vec<(String, u64)>) -> Vec<(String, u64, Option<u64>)> {
        stream::iter(requests)
            .map(|(chat, time)| async move {
                let timestamp = async {
                    let receipt = Client::message_service()
                        .ok()?
                        .get_p2p_message_receipt(&chat)
                        .await
                        .ok()?;
                    (receipt.conversation_id == chat).then_some(receipt.timestamp)
                }
                .await;
                (chat, time, timestamp)
            })
            .buffer_unordered(6)
            .collect()
            .await
    }
    pub fn finish_receipt(&mut self, chat: &str, time: u64, result: Option<u64>) {
        if self.indicators.requested.get(chat) != Some(&time) {
            return;
        }
        if let Some(through) = result {
            self.peer_read(chat, through)
        } else {
            self.indicators.requested.remove(chat);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mentions_survive_late_row_creation_and_are_cleared_by_message_and_time() {
        let mut s = ConversationStore::default();
        let chat = "me|2|team";
        let incoming = |i: u64, who: &str| nim::Message {
            conversation_id: chat.into(),
            conversation_type: ConversationType::Team,
            message_client_id: i.to_string(),
            create_time: i,
            sender_id: "alice".into(),
            server_extension: Some(
                serde_json::json!({"yxAitMsg":{(who):{"text":"@名称"}}}).to_string(),
            ),
            ..Default::default()
        };
        s.receive_mentions("me", None, &[incoming(1, "alice")], false);
        assert!(!s.mentioned(chat));
        s.receive_mentions(
            "me",
            None,
            &[incoming(2, "me"), incoming(3, "ait_all")],
            false,
        );
        s.upsert(ConversationRow {
            id: chat.into(),
            unread: 3,
            last_time: 3,
            ..Default::default()
        });
        s.forget_mention(chat, "2");
        assert!(s.mentioned(chat));
        s.receive_mentions("me", None, &[incoming(3, "alice")], true);
        assert!(!s.mentioned(chat));
        s.receive_mentions("me", None, &[incoming(3, "me")], false);
        s.mark_read(chat);
        s.receive_mentions("me", None, &[incoming(2, "me")], false);
        assert!(!s.mentioned(chat));
        s.receive_mentions("me", None, &[incoming(4, "me")], false);
        s.clear_mentions(chat, 3);
        assert!(s.mentioned(chat));
        s.delete(&[chat.into()]);
        assert!(!s.mentioned(chat));
    }
    #[test]
    fn stale_receipts_never_undo_live_acknowledgement_or_reappear_after_deletion() {
        let mut s = ConversationStore::default();
        let id = "me|1|alice";
        s.upsert(ConversationRow {
            id: id.into(),
            last_time: 5,
            outgoing_receipt: true,
            ..Default::default()
        });
        assert_eq!(s.receipt_requests().len(), 1);
        assert!(s.receipt_requests().is_empty());
        s.peer_read(id, 7);
        s.finish_receipt(id, 5, Some(2));
        assert_eq!(s.peer_read_time(id), 7);
        s.delete(&[id.to_owned()]);
        s.finish_receipt(id, 5, Some(9));
        assert_eq!(s.peer_read_time(id), 0);
    }
}
