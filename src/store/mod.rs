//! Account-scoped state. SDK snapshots, live events and command results flow
//! through the same stores. No GPUI entities, window handles or credentials.
mod ai;
mod robots;
pub use robots::{Robot, RobotStore};
mod collections;
mod conversations;
mod desktop;
mod login;
pub use login::{LoginOptions, SmsStore};
mod directory;
pub use desktop::{ClosePreference, DesktopPreferences, Language};
pub mod events;
mod forward;
mod media;
mod messages;
mod wire;
pub use forward::{ForwardRequest, ForwardResult, MergeCard, TranscriptLine};
pub use media::Playback;
mod notifications;
mod presence;
pub use presence::PresenceStore;
mod relationships;
mod settings;
mod team;
pub use notifications::{Notice, Notifications};
pub use team::{TeamAccess, TeamAction};

#[cfg(test)]
use crate::model::ConversationRow;
use crate::sdk;
pub use ai::{AiStore, TurnState};
pub use collections::{CollectionChange, CollectionStore};
pub use conversations::{ConversationAction, ConversationStore};
pub use directory::ContactStore;
pub use messages::{
    FirstState, MessageAction, MessageStore, PickedFile, ReceiptState, Selection, SendRequest,
    TopicRow, TopicStore, mentions,
};
pub use relationships::{Application as ContactApplication, ContactLookup, MemberAction};
pub use settings::{Profile, Setting, SettingsStore};

#[derive(Default)]
pub struct RootStore {
    account: String,
    pub connection: nim::ConnectStatus,
    pub conversations: ConversationStore,
    pub messages: MessageStore,
    pub directory: ContactStore,
    pub friend_lookup: relationships::ContactLookup,
    pub team_lookup: relationships::ContactLookup,
    pub collections: CollectionStore,
    pub settings: SettingsStore,
    pub notifications: Notifications,
    pub presence: PresenceStore,
    pub ai: AiStore,
    pub robots: RobotStore,
    pub playback: Option<Playback>,
    generation: u64,
}

impl RootStore {
    pub fn update_preferences(&mut self, next: sdk::Preferences) {
        if self.settings.cloud_search() != next.cloud_search {
            self.messages.clear_search();
        }
        self.settings.preferences = next;
    }
    pub fn begin_search(&mut self, keyword: &str, global: bool) -> Option<messages::SearchRequest> {
        self.messages
            .begin_search_in(keyword, global, self.settings.cloud_search())
    }
    pub fn account(&self) -> &str {
        &self.account
    }

    pub fn begin_friend_search(&mut self, account: &str) -> Option<u64> {
        self.friend_lookup.search(account, &self.account)
    }

    pub fn session(&self) -> u64 {
        self.generation
    }

    pub fn reset(&mut self) {
        *self = Self {
            generation: self.generation.wrapping_add(1),
            ..Self::default()
        };
    }

    pub fn login(&mut self, result: sdk::LoginResult) {
        self.reset();
        self.account = result.account;
        self.connection = nim::ConnectStatus::Connected;
        self.settings.preferences = result.preferences;
        self.conversations.mode = result.preferences.conversations;
        self.conversations.replace(result.conversations.into_iter());
    }

    pub fn delete_conversations(&mut self, ids: &[String]) -> bool {
        self.notifications.delete(ids);
        self.conversations.delete(ids);
        self.messages.delete_conversations(ids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ContactRow;

    fn message(chat: &str, id: &str, text: &str) -> nim::Message {
        nim::Message {
            conversation_id: chat.into(),
            message_client_id: id.into(),
            text: text.into(),
            ..Default::default()
        }
    }

    #[test]
    fn drafts_and_history_are_scoped_to_the_selected_conversation() {
        let mut data = RootStore::default();
        let chat = &mut data.messages;
        chat.select("a".into());
        let stale = chat.revision();
        chat.set_draft("还没发".into());
        chat.apply_messages(vec![message("a", "1", "甲")]);
        assert!(chat.reply("1"));
        chat.select("b".into());
        chat.apply_messages(vec![message("a", "2", "延迟返回")]);
        assert!(
            chat.rows().is_empty() && chat.composer_label().is_empty() && chat.draft().is_empty()
        );
        chat.select("a".into());
        assert_eq!(chat.draft(), "还没发");
        assert!(!chat.accept_history(stale, vec![message("a", "1", "过期结果")]));
        chat.apply_messages(vec![message("a", "2", "实时更新")]);
        chat.delete("a", "1");
        assert!(chat.accept_history(
            chat.revision(),
            vec![message("a", "1", "已删除"), message("a", "2", "旧消息")]
        ));
        assert_eq!(chat.rows().len(), 1);
        assert_eq!(chat.rows()[0].text, "实时更新");
        assert!(data.delete_conversations(&["a".into()]));
        assert!(data.messages.selected().is_none() && data.messages.draft().is_empty());
    }

    #[test]
    fn local_alias_survives_late_conversation_updates_and_clears() {
        let mut root = RootStore::default();
        root.login(crate::sdk::LoginResult {
            account: "me".into(),
            ..Default::default()
        });
        let row = ConversationRow {
            id: "me|1|friend".into(),
            title: "旧称".into(),
            ..Default::default()
        };
        root.conversations.upsert(row.clone());
        root.directory.upsert(ContactRow {
            kind: "好友".into(),
            id: "friend".into(),
            nickname: Some("昵称".into()),
            title: "昵称".into(),
            ..Default::default()
        });
        root.set_alias("friend", "新备注".into());
        root.conversations.upsert(row);
        assert_eq!(root.conversations.filtered("新备注").len(), 1);
        root.set_alias("friend", String::new());
        assert_eq!(root.conversations.rows()[0].title, "昵称");
    }
    #[test]
    fn refresh_does_not_restore_old_data_or_drop_failed_sections() {
        let mut data = RootStore::default();
        let dir = &mut data.directory;
        let first = dir.begin_refresh();
        let last = dir.begin_refresh();
        dir.upsert(ContactRow {
            kind: "好友".into(),
            id: "a".into(),
            ..Default::default()
        });
        assert!(dir.apply_snapshot(
            last,
            sdk::ContactsSnapshot {
                unavailable: vec!["好友"],
                ..Default::default()
            }
        ));
        assert!(!dir.apply_snapshot(first, Default::default()));
        assert!(dir.friend("a").is_some());
        dir.select(Some("t".into()));
        let members = dir.begin_members();
        dir.select(Some("t2".into()));
        dir.select(Some("t".into()));
        assert!(!dir.accepts_members("t", members));
        let session = data.session();
        data.reset();
        assert_ne!(session, data.session());
        assert!(data.directory.rows.is_empty());
    }

    #[test]
    fn duplicate_deleted_and_other_chat_deliveries_do_not_signal_unread() {
        let mut data = RootStore::default();
        data.messages.select("a".into());
        let receive = |data: &mut RootStore, chat: &str, id: &str| {
            let event = nim::MessageEvent::ReceiveMessages(vec![message(chat, id, "消息")]);
            matches!(
                data.apply(events::Event::Message(Box::new(event))),
                events::Effect::ReadSelected
            )
        };
        assert!(!receive(&mut data, "b", "1"));
        assert!(receive(&mut data, "a", "1"));
        assert!(!receive(&mut data, "a", "1"));
        data.messages.delete("a", "1");
        assert!(!receive(&mut data, "a", "1"));
        data.messages.mark_message_recalled("a", "2");
        assert!(!receive(&mut data, "a", "2"));
        assert!(receive(&mut data, "a", "3"));
    }

    #[test]
    fn live_receipts_and_conversation_changes_are_merged() {
        let mut store = RootStore::default();
        for (id, t) in [("one", 10), ("two", 20)] {
            store.conversations.upsert(ConversationRow {
                id: id.into(),
                updated_at: t,
                ..Default::default()
            });
        }
        store.conversations.set_pinned("one", true);
        assert_eq!(store.conversations.rows()[0].id, "one");
        store.messages.select("one".into());
        store.messages.apply_messages(vec![nim::Message {
            is_self: true,
            create_time: 42,
            ..message("one", "1", "内容")
        }]);
        for (id, read) in [("two", false), ("one", true)] {
            store.apply(events::Event::Message(Box::new(
                nim::MessageEvent::ReceiveP2PMessageReadReceipts(vec![
                    nim::P2PMessageReadReceipt {
                        conversation_id: id.into(),
                        timestamp: 42,
                        ..Default::default()
                    },
                ]),
            )));
            assert_eq!(store.messages.rows()[0].peer_read, read);
        }
    }
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;
    use events::Event;
    #[test]
    fn settings_and_lookup_reject_stale_updates_and_reset_on_logout() {
        let mut data = RootStore::default();
        data.login(sdk::LoginResult {
            account: "me".into(),
            ..Default::default()
        });
        let previous = data.directory.block_revision();
        data.apply(Event::User(Box::new(nim::UserEvent::BlockListAdded(
            nim::User {
                account_id: "alice".into(),
                ..Default::default()
            },
        ))));
        assert!(!data.directory.accept_block_list(previous, vec![]));
        assert_eq!(data.directory.block_list(), &["alice"]);
        data.apply(Event::Setting(
            nim::SettingEvent::PushMobileOnDesktopOnline(true),
        ));
        data.settings.initialize(Setting::MobilePush, false);
        assert_eq!(data.settings.begin_toggle(Setting::MobilePush), Some(false));
        assert_eq!(data.settings.begin_toggle(Setting::MobilePush), None);
        data.settings.finish_toggle(Setting::MobilePush, None);
        assert!(data.settings.checked(Setting::MobilePush));
        let stale = data.friend_lookup.search("alice", "me").unwrap();
        data.friend_lookup.clear();
        let current = data.friend_lookup.search("bob", "me").unwrap();
        data.friend_lookup
            .accept_user(&data.directory, stale, Ok(None));
        assert!(data.friend_lookup.busy());
        data.friend_lookup.accept_user(
            &data.directory,
            current,
            Ok(Some(nim::User {
                account_id: "bob".into(),
                ..Default::default()
            })),
        );
        assert_eq!(data.friend_lookup.result().unwrap().id, "bob");
        data.ai.set_draft("a", "问题".into());
        data.ai.begin("a");
        data.ai.update("a", "回答".into());
        assert!(data.ai.history("b").is_empty());
        data.reset();
        assert!(data.friend_lookup.result().is_none());
        assert!(!data.settings.available(Setting::MobilePush));
        assert!(data.directory.block_list().is_empty());
        assert!(data.ai.history("a").is_empty());
    }

    #[test]
    fn an_inflight_directory_snapshot_cannot_undo_a_deletion_or_alias_change() {
        let friend = |id: &str| crate::model::ContactRow {
            id: id.into(),
            kind: "好友".into(),
            title: id.into(),
            ..Default::default()
        };
        let mut directory = ContactStore::default();
        directory.upsert(friend("a"));
        directory.upsert(friend("b"));
        directory.select(Some("b".into()));
        let revision = directory.begin_refresh();
        directory.remove("a", "好友");
        directory.set_alias("b", "新备注".into());
        assert!(directory.apply_snapshot(
            revision,
            sdk::ContactsSnapshot {
                rows: vec![friend("a"), friend("b"), friend("c")],
                ..Default::default()
            }
        ));
        assert!(directory.friend("a").is_none());
        assert_eq!(directory.selected(), Some("b"));
        assert_eq!(directory.friend("b").unwrap().title, "新备注");
        assert!(directory.friend("c").is_some());
    }

    #[test]
    fn group_membership_and_partial_failures_are_idempotent() {
        let mut root = RootStore::default();
        for id in ["a", "b"] {
            root.conversations.upsert(ConversationRow {
                id: id.into(),
                ..Default::default()
            });
        }
        let group = nim::ConversationGroup {
            group_id: "g".into(),
            ..Default::default()
        };
        root.apply(Event::Group(
            nim::ConversationGroupEvent::ConversationGroupCreated(group.clone()),
        ));
        let complete = root.conversations.group_created(
            nim::ConversationGroupResult {
                group,
                failed_list: vec![nim::ConversationOperationResult {
                    conversation_id: "b".into(),
                    ..Default::default()
                }],
            },
            vec!["a".into(), "b".into()],
        );
        assert!(!complete);
        assert_eq!(root.conversations.groups().len(), 1);
        assert_eq!(root.conversations.filtered("").len(), 1);
        let revision = root.conversations.group_revision();
        root.conversations.set_membership("g", "b".into(), true);
        assert!(
            !root
                .conversations
                .accept_group_members("g".into(), revision, Default::default())
        );
        root.apply(Event::Group(
            nim::ConversationGroupEvent::ConversationsRemovedFromGroup(
                "g".into(),
                vec!["a".into()],
            ),
        ));
        assert_eq!(root.conversations.filtered("")[0].id, "b");
        assert_eq!(root.conversations.group_indices(), Some(vec![1]));
        root.conversations.remove_group("g");
        assert_eq!(root.conversations.group_indices(), None);
        assert_eq!(root.conversations.filtered("").len(), 2);
    }
}
