//! Account-scoped notification policy. Only opaque keys reach the platform's
//! click handler. Dropping a session invalidates all prior click targets.
use super::{Language, RootStore, Setting};
use nim::{ConversationType, Message, MessageType};
use std::collections::VecDeque;

#[derive(Default)]
pub struct Notifications {
    enabled: bool,
    authorizing: bool,
    seen: VecDeque<(String, String)>,
    targets: VecDeque<(u64, String, Option<nim::TopicRefer>)>,
}

pub struct Notice {
    pub key: u64,
    pub title: String,
    pub body: String,
}

impl Notifications {
    pub fn enabled(&self) -> bool {
        self.enabled
    }
    pub fn pending(&self) -> bool {
        self.authorizing
    }
    pub fn request(&mut self) -> bool {
        if self.authorizing || self.enabled {
            return false;
        }
        self.authorizing = true;
        true
    }
    pub fn set(&mut self, enabled: bool) {
        self.authorizing = false;
        self.enabled = enabled;
        if !enabled {
            self.targets.clear();
        }
    }
    pub fn take_target(&mut self, key: u64) -> Option<String> {
        self.take_route(key).map(|(id, _)| id)
    }
    pub fn take_route(&mut self, key: u64) -> Option<(String, Option<nim::TopicRefer>)> {
        let i = self.targets.iter().position(|(id, ..)| *id == key)?;
        self.targets.remove(i).map(|(_, id, topic)| (id, topic))
    }
    pub(super) fn delete(&mut self, ids: &[String]) {
        self.targets.retain(|(_, id, _)| !ids.contains(id));
    }
}

fn plain(input: &str, max: usize) -> String {
    input
        .chars()
        .filter(|c| !c.is_control())
        .take(max)
        .collect()
}

impl RootStore {
    /// Called before merging a receive event so we can skip existing history.
    pub fn desktop_notice(&mut self, batch: &[Message], chat_visible: bool) -> Option<Notice> {
        self.desktop_notice_in(batch, chat_visible, Language::default())
    }

    pub fn desktop_notice_in(
        &mut self,
        batch: &[Message],
        chat_visible: bool,
        language: Language,
    ) -> Option<Notice> {
        let mut last = None;
        let mut count = 0;
        for m in batch {
            if m.is_self
                || m.sender_id == self.account
                || m.is_deleted
                || m.message_type == MessageType::Notification
                || m.conversation_id.is_empty()
                || m.message_client_id.is_empty()
                || !m.push_config.push_enabled
                || !m.message_config.unread_enabled
            {
                continue;
            }
            let key = (m.conversation_id.clone(), m.message_client_id.clone());
            if self.notifications.seen.contains(&key) {
                continue;
            }
            self.notifications.seen.push_back(key);
            if self.notifications.seen.len() > 512 {
                self.notifications.seen.pop_front();
            }
            let selected = self.messages.selected() == Some(m.conversation_id.as_str())
                && self.messages.in_scope(m);
            if let Some(t) = m.topic_refer.as_ref()
                && (!t.conversation_id.is_empty() && t.conversation_id != m.conversation_id
                    || self
                        .messages
                        .topics
                        .was_removed(&m.conversation_id, &t.topic_id))
            {
                continue;
            }
            if !self.notifications.enabled
                || self.settings.checked(Setting::DoNotDisturb)
                || selected && (chat_visible || !self.messages.is_new_incoming(m))
                || self.directory.block_list().contains(&m.sender_id)
                || self
                    .conversations
                    .get(&m.conversation_id)
                    .is_some_and(|r| r.muted)
            {
                continue;
            }
            count += 1;
            last = Some(m);
        }
        let m = last?;
        let sender = self
            .directory
            .friend(&m.sender_id)
            .map(|c| c.title.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if m.sender_name.is_empty() {
                    &m.sender_id
                } else {
                    &m.sender_name
                }
            });
        let summary = if super::MergeCard::from_message(m).is_some() {
            language.text("[聊天记录]", "[Chat History]").to_owned()
        } else if matches!(m.message_type, MessageType::Text | MessageType::Custom)
            && !m.text.is_empty()
        {
            plain(&m.text, 120)
        } else {
            language.message_label(m.message_type).to_owned()
        };
        let (title, body) = if count > 1 {
            let title = match language {
                Language::Chinese => format!("收到 {count} 条新消息"),
                Language::English => format!("You have {count} new messages"),
            };
            (title, language.text("点击查看", "Click to view").to_owned())
        } else if matches!(
            m.conversation_type,
            ConversationType::Team | ConversationType::SuperTeam
        ) {
            let title = self
                .conversations
                .get(&m.conversation_id)
                .map(|row| row.title.as_str())
                .unwrap_or(&m.receiver_id);
            (
                plain(title, 64),
                format!("{}: {summary}", plain(sender, 48)),
            )
        } else {
            (plain(sender, 64), summary)
        };
        let key = self.notifications.next_key();
        let topic = m
            .topic_refer
            .as_ref()
            .filter(|r| !r.topic_id.is_empty())
            .map(|r| nim::TopicRefer {
                conversation_id: m.conversation_id.clone(),
                ..r.clone()
            });
        self.notifications
            .targets
            .push_back((key, m.conversation_id.clone(), topic));
        if self.notifications.targets.len() > 128 {
            self.notifications.targets.pop_front();
        }
        Some(Notice { key, title, body })
    }
}

impl Notifications {
    fn next_key(&self) -> u64 {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_micros() as u64;
        NEXT.fetch_max(now, Ordering::Relaxed);
        NEXT.fetch_add(1, Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ConversationRow;
    fn message(n: usize) -> Message {
        Message {
            conversation_id: "me|2|team".into(),
            sender_id: "alice".into(),
            sender_name: "甲".into(),
            conversation_type: ConversationType::Team,
            message_client_id: n.to_string(),
            text: "新消息".into(),
            ..Default::default()
        }
    }
    #[test]
    fn notification_policy_filters_and_combines_before_routing_clicks() {
        let mut s = RootStore {
            account: "me".into(),
            ..Default::default()
        };
        let id = message(0).conversation_id;
        s.conversations.upsert(ConversationRow {
            id: id.clone(),
            title: "小组".into(),
            ..Default::default()
        });
        assert!(s.desktop_notice(&[message(0)], false).is_none());
        assert!(s.notifications.request() && !s.notifications.request());
        s.notifications.set(true);
        s.messages.select(id.clone());
        assert!(s.desktop_notice(&[message(1)], true).is_none());
        let notice = s.desktop_notice(&[message(2)], false).unwrap();
        assert_eq!(
            (notice.title.as_str(), notice.body.as_str()),
            ("小组", "甲: 新消息")
        );
        assert!(s.desktop_notice(&[message(2)], false).is_none());
        assert_eq!(s.notifications.take_target(notice.key), Some(id.clone()));
        assert_eq!(s.notifications.take_target(notice.key), None);
        let group = s
            .desktop_notice(
                &[
                    message(3),
                    message(4),
                    Message {
                        is_self: true,
                        ..message(5)
                    },
                    Message {
                        message_type: MessageType::Notification,
                        ..message(6)
                    },
                ],
                false,
            )
            .unwrap();
        assert_eq!(group.title, "收到 2 条新消息");
        s.conversations.set_muted(&id, true);
        assert!(s.desktop_notice(&[message(7)], false).is_none());
        s.conversations.set_muted(&id, false);
        s.settings.initialize(Setting::DoNotDisturb, true);
        assert!(s.desktop_notice(&[message(8)], false).is_none());
        s.reset();
        assert!(s.notifications.take_target(group.key).is_none());
        assert!(!s.notifications.enabled());
    }

    #[test]
    fn desktop_notice_preserves_names_and_literal_text_in_both_languages() {
        let mut s = RootStore::default();
        s.notifications.set(true);
        let mut m = message(1);
        m.sender_name = "文件消息".into();
        m.text = "[图片消息]".into();
        let en = Language::English;
        let first = s.desktop_notice_in(&[m], false, en).unwrap();
        assert_eq!(first.body, "文件消息: [图片消息]");
        let mut image = message(2);
        image.message_type = MessageType::Image;
        let second = s.desktop_notice_in(&[image], false, en).unwrap();
        assert_eq!(second.body, "甲: [Image Message]");
        let combined = s
            .desktop_notice_in(&[message(3), message(4)], false, en)
            .unwrap();
        assert_eq!(combined.title, "You have 2 new messages");
        assert_eq!(combined.body, "Click to view");
    }
}
