//! Keep a bounded list of recall notices per login. Only the author's editable
//! text is retained for two minutes. Restoring a chat never restarts the timer.
use super::*;
use std::time::{Duration, Instant};

const EDIT_WINDOW: Duration = Duration::from_secs(120);
const MAX_NOTICES: usize = 256;

pub(super) struct Recall {
    pub(super) at: Instant,
    pub(super) placeholder: Message,
    pub(super) editable: Option<Box<Message>>,
}

pub(super) fn placeholder(m: &Message) -> Message {
    Message {
        conversation_id: m.conversation_id.clone(),
        conversation_type: m.conversation_type,
        message_client_id: m.message_client_id.clone(),
        message_server_id: m.message_server_id.clone(),
        create_time: m.create_time,
        sender_id: m.sender_id.clone(),
        is_self: m.is_self,
        message_type: m.message_type,
        topic_refer: m.topic_refer.clone(),
        ..Default::default()
    }
}

impl ChatMessage {
    pub fn recall_expired(&self) -> bool {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        now.saturating_sub(Duration::from_millis(self.timestamp)) > EDIT_WINDOW
    }
}

impl MessageStore {
    pub fn expire_recalls(&mut self) {
        for recall in self.recent_recalls.values_mut() {
            if recall.at.elapsed() >= EDIT_WINDOW {
                recall.editable = None;
            }
        }
    }
    pub fn next_recall_expiry(&self) -> Option<Duration> {
        self.recent_recalls
            .values()
            .filter(|r| r.editable.is_some())
            .map(|r| EDIT_WINDOW.saturating_sub(r.at.elapsed()))
            .min()
    }
    pub(super) fn reedit_source(&self, id: &str) -> Option<&Message> {
        if !self.get(id)?.recalled {
            return None;
        }
        let r = self
            .recent_recalls
            .get(&(self.selected()?.to_owned(), id.to_owned()))?;
        if r.at.elapsed() >= EDIT_WINDOW {
            return None;
        }
        r.editable.as_deref()
    }
    pub fn can_reedit(&self, id: &str) -> bool {
        self.reedit_source(id).is_some()
    }

    pub fn mark_message_recalled(&mut self, chat: &str, id: &str) {
        self.record_recall(chat, id, None, true);
    }

    pub(super) fn confirm_recall(&mut self, original: Message) {
        let key = (
            original.conversation_id.clone(),
            original.message_client_id.clone(),
        );
        // An SDK notification can precede the completion of our own revoke call.
        // Only the confirmed request still has the unredacted source in that case.
        if let Some(notice) = self.recent_recalls.get_mut(&key) {
            if notice.at.elapsed() < EDIT_WINDOW
                && original.is_self
                && original.message_type == nim::MessageType::Text
                && !original.text.is_empty()
                && notice.editable.is_none()
            {
                notice.editable = Some(Box::new(original));
            }
            return;
        }
        self.record_recall(&key.0, &key.1, Some(original), true);
    }

    pub(super) fn record_recall(
        &mut self,
        chat: &str,
        id: &str,
        source: Option<Message>,
        editable: bool,
    ) {
        if id.is_empty() {
            return;
        }
        self.search.remove(chat, id);
        self.topics.invalidate(chat, id, true);
        for (_, draft) in self.drafts.iter_mut().filter(|(k, _)| k.chat == chat) {
            draft.invalidate(id);
        }
        let current = self.selected() == Some(chat);
        let key = (chat.to_owned(), id.to_owned());
        if current && self.deleted.contains(id) {
            return;
        }
        let local = current.then(|| self.get(id)).flatten();
        if !self.recent_recalls.contains_key(&key)
            && let Some(original) = local.map(|m| &m.source).or(source.as_ref())
            && original.conversation_id == chat
            && original.message_client_id == id
            && !(current
                && self
                    .cleared_through
                    .is_some_and(|t| original.create_time <= t))
        {
            let notice = Recall {
                at: Instant::now(),
                placeholder: placeholder(original),
                editable: (editable
                    && original.is_self
                    && original.message_type == nim::MessageType::Text
                    && !original.text.is_empty())
                .then(|| Box::new(original.clone())),
            };
            self.recent_recalls.insert(key, notice);
            if self.recent_recalls.len() > MAX_NOTICES
                && let Some(old) = self
                    .recent_recalls
                    .iter()
                    .min_by_key(|(_, r)| r.at)
                    .map(|(k, _)| k.clone())
            {
                self.recent_recalls.remove(&old);
            }
        }
        if !current {
            return;
        }
        self.recalled.insert(id.to_owned());
        if let Some(ids) = &mut self.selection {
            ids.remove(id);
        }
        self.composer.invalidate(id);
        if let Some(&index) = self.row_indices.get(id) {
            let m = &mut self.rows[index];
            m.recalled = true;
            m.text = "[消息已撤回]".to_owned();
            m.source = placeholder(&m.source);
            m.attachment = None;
        } else if let Some(message) = source {
            self.apply_messages(vec![placeholder(&message)]);
        }
    }

    pub(in crate::store) fn recall_event(
        &mut self,
        item: nim::MessageRevokeNotification,
        me: &str,
    ) {
        let r = item.message_refer;
        let chat = r.conversation_id.clone();
        let id = r.message_client_id.clone();
        let online = !matches!(
            item.notification_source,
            nim::NotificationSource::Offline | nim::NotificationSource::Roaming
        );
        let author = r.sender_id == me
            && (item.revoke_account_id.is_empty() || item.revoke_account_id == me);
        let source = item
            .message
            .filter(|m| m.conversation_id == chat && m.message_client_id == id)
            .or_else(|| {
                (r.create_time > 0).then(|| Message {
                    conversation_id: r.conversation_id,
                    conversation_type: r.conversation_type,
                    message_client_id: r.message_client_id,
                    message_server_id: r.message_server_id,
                    create_time: r.create_time,
                    is_self: r.sender_id == me,
                    sender_id: r.sender_id,
                    ..Default::default()
                })
            });
        self.record_recall(&chat, &id, source, author && online);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{
        RootStore,
        events::{Effect, Event},
    };
    use nim::{MessageEvent, MessageRevokeNotification, NotificationSource};
    #[test]
    fn early_sdk_notification_does_not_erase_the_pending_author_copy() {
        let mut s = MessageStore::default();
        let chat = "me|1|peer";
        s.select(chat.into());
        let original = Message {
            conversation_id: chat.into(),
            message_client_id: "id".into(),
            message_type: nim::MessageType::Text,
            sender_id: "me".into(),
            is_self: true,
            text: "原文".into(),
            create_time: 20,
            ..Default::default()
        };
        s.apply_messages(vec![original.clone()]);
        let req = s
            .action("id", super::super::MessageAction::Revoke, "me")
            .unwrap();
        let notification = MessageRevokeNotification {
            message_refer: super::super::actions::message_refer(&original),
            notification_source: NotificationSource::Roaming,
            ..Default::default()
        };
        s.recall_event(notification, "me");
        assert!(!s.can_reedit("id"));
        s.finish_action(req, true);
        assert!(s.reedit_recalled("id"));
        assert_eq!(s.draft(), "原文");
    }

    #[test]
    fn offline_notice_hides_old_previews_without_starting_a_new_edit_window() {
        let mut s = RootStore::default();
        s.login(crate::sdk::LoginResult {
            account: "me".into(),
            ..Default::default()
        });
        let chat = "me|1|peer";
        let original = Message {
            conversation_id: chat.into(),
            message_client_id: "old".into(),
            message_type: nim::MessageType::Text,
            sender_id: "me".into(),
            is_self: true,
            text: "原文".into(),
            create_time: 20,
            ..Default::default()
        };
        let row = crate::model::ConversationRow {
            id: chat.into(),
            last_message_id: Some("old".into()),
            subtitle: "原文".into(),
            outgoing_receipt: true,
            last_time: 20,
            ..Default::default()
        };
        s.conversations.upsert(row.clone());
        let notification = MessageRevokeNotification {
            message_refer: super::super::actions::message_refer(&original),
            message: Some(original.clone()),
            notification_source: NotificationSource::Offline,
            revoke_account_id: "me".into(),
            ..Default::default()
        };
        let event = Event::Message(Box::new(MessageEvent::MessageRevokeNotifications(vec![
            notification,
        ])));
        assert!(matches!(s.apply(event), Effect::Recall));
        s.messages.select(chat.into());
        s.messages
            .accept_history(s.messages.revision(), vec![original]);
        assert!(s.messages.get("old").unwrap().recalled);
        assert!(s.messages.get("old").unwrap().source.text.is_empty());
        assert!(!s.messages.can_reedit("old") && s.messages.next_recall_expiry().is_none());
        s.conversations.upsert(crate::model::ConversationRow {
            last_message_id: Some("prior".into()),
            last_time: 12,
            ..row.clone()
        });
        assert_eq!(
            s.conversations.get(chat).unwrap().subtitle,
            "撤回了一条消息"
        );
        s.conversations.upsert(row.clone());
        let notice = s.conversations.get(chat).unwrap();
        assert!(
            !notice.outgoing_receipt
                && notice.subtitle_is_label
                && notice.subtitle == "撤回了一条消息"
        );
        s.conversations.upsert(crate::model::ConversationRow {
            last_message_id: Some("next".into()),
            subtitle: "新消息".into(),
            ..row
        });
        s.conversations.recall_preview(chat, "old", 20);
        assert_eq!(s.conversations.get(chat).unwrap().subtitle, "新消息");
    }
}
