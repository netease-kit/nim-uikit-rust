//! Subscribe once per login. Dropping the owning task releases all streams.
use super::RootStore;
use crate::model::{self, ContactRow, ConversationRow};
use futures_util::{
    StreamExt,
    stream::{LocalBoxStream, SelectAll},
};
use nim::{Client, FriendEvent, LocalConversationEvent, MessageEvent, TeamEvent};

pub enum Event {
    Login(Box<nim::LoginEvent>),
    Connection(Box<nim::LoginDetailEvent>),
    Message(Box<MessageEvent>),
    Topic(Box<nim::TopicEvent>),
    Presence(nim::SubscribeEvent),
    Conversation(LocalConversationEvent),
    Cloud(nim::ConversationEvent),
    Friend(Box<FriendEvent>),
    Team(Box<TeamEvent>),
    User(Box<nim::UserEvent>),
    Setting(nim::SettingEvent),
    Group(nim::ConversationGroupEvent),
}

#[derive(Default)]
pub enum Effect {
    #[default]
    Render,
    ClearComposer,
    KickedOffline,
    Reconnected,
    RefreshDirectory,
    TeamRemoved(TeamRemoval),
    RemoveExitNotices(Vec<String>),
    RefreshMembers,
    RefreshRoster,
    ReadSelected,
    Recall,
    ReloadCloud,
    CloudSyncFailed,
}

pub struct TeamRemoval {
    pub chat: String,
    pub close: bool,
    pub delete: bool,
}

pub fn subscribe(
    mode: crate::sdk::ConversationMode,
) -> SelectAll<LocalBoxStream<'static, nim::Result<Event>>> {
    let mut streams: SelectAll<LocalBoxStream<'static, nim::Result<Event>>> = SelectAll::new();
    macro_rules! listen {
        ($service:ident, $convert:expr) => {
            listen!($service, subscribe, $convert)
        };
        ($service:ident, $method:ident, $convert:expr) => {
            match Client::$service().and_then(|s| s.$method()) {
                Ok(stream) => streams.push(stream.map(|item| item.map($convert)).boxed_local()),
                Err(error) => streams
                    .push(futures_util::stream::once(async move { Err(error) }).boxed_local()),
            }
        };
    }
    listen!(login_service, |e| Event::Login(Box::new(e)));
    listen!(login_service, subscribe_detail, |e| Event::Connection(
        Box::new(e)
    ));
    listen!(subscription_service, Event::Presence);
    listen!(topic_service, |e| Event::Topic(Box::new(e)));
    listen!(message_service, |e| Event::Message(Box::new(e)));
    match mode {
        crate::sdk::ConversationMode::Local => {
            listen!(local_conversation_service, Event::Conversation)
        }
        crate::sdk::ConversationMode::Cloud => {
            listen!(conversation_service, Event::Cloud);
            listen!(conversation_group_service, Event::Group);
        }
    }
    listen!(friend_service, |e| Event::Friend(Box::new(e)));
    listen!(team_service, |e| Event::Team(Box::new(e)));
    listen!(user_service, |e| Event::User(Box::new(e)));
    listen!(setting_service, Event::Setting);
    streams
}

impl RootStore {
    pub fn apply(&mut self, event: Event) -> Effect {
        match event {
            Event::Login(event) => match *event {
                nim::LoginEvent::KickedOffline(_) => Effect::KickedOffline,
                _ => Effect::Render,
            },
            Event::Connection(event) => {
                use nim::{ConnectStatus, LoginDetailEvent};
                let old = self.connection;
                match *event {
                    LoginDetailEvent::ConnectStatus(status) => self.connection = status,
                    LoginDetailEvent::Disconnected(_) | LoginDetailEvent::ConnectFailed(_) => {
                        self.connection = ConnectStatus::Disconnected
                    }
                    _ => return Effect::Render,
                }
                if self.connection == ConnectStatus::Connected && old != self.connection {
                    Effect::Reconnected
                } else {
                    Effect::Render
                }
            }
            Event::Presence(event) => {
                if let nim::SubscribeEvent::UserStatusChanged(items) = event {
                    self.presence.apply(items)
                }
                Effect::Render
            }
            Event::Topic(event) => {
                match *event {
                    nim::TopicEvent::TopicAdded(t) | nim::TopicEvent::TopicUpdated(t) => {
                        self.messages.upsert_topic(t);
                    }
                    nim::TopicEvent::TopicsRemoved(items) => {
                        let mut cleared = false;
                        for r in items {
                            cleared |= self.messages.remove_topic(&r.conversation_id, &r.topic_id);
                        }
                        if cleared {
                            return Effect::ClearComposer;
                        }
                    }
                    _ => {}
                }
                Effect::Render
            }
            Event::Message(event) => self.apply_message(*event),
            Event::Conversation(event)
                if self.conversations.mode() == crate::sdk::ConversationMode::Local =>
            {
                self.apply_conversation(event)
            }
            Event::Cloud(event)
                if self.conversations.mode() == crate::sdk::ConversationMode::Cloud =>
            {
                self.apply_cloud(event)
            }
            Event::Cloud(_) | Event::Conversation(_) => Effect::Render,
            Event::Friend(event) => self.apply_friend(*event),
            Event::Team(event) => self.apply_team(*event),
            Event::User(event) => self.apply_user(*event),
            Event::Setting(event) => self.apply_setting(event),
            Event::Group(event) => {
                self.conversations.apply_group(event);
                Effect::Render
            }
        }
    }

    fn apply_user(&mut self, event: nim::UserEvent) -> Effect {
        match event {
            nim::UserEvent::BlockListAdded(user) => {
                self.directory.set_blocked(user.account_id, true)
            }
            nim::UserEvent::BlockListRemoved(id) => self.directory.set_blocked(id, false),
            nim::UserEvent::UserProfileChanged(users) => {
                let mut refresh = false;
                for user in users {
                    if user.account_id == self.account {
                        self.settings.update_user(user);
                    } else {
                        refresh |= self.directory.friend(&user.account_id).is_some();
                        self.directory.update_profile(user);
                    }
                }
                if refresh {
                    return Effect::RefreshDirectory;
                }
            }
            _ => {}
        }
        Effect::Render
    }
    fn apply_setting(&mut self, event: nim::SettingEvent) -> Effect {
        match event {
            nim::SettingEvent::PushMobileOnDesktopOnline(on) => {
                self.settings.mobile_push_changed(on)
            }
            nim::SettingEvent::P2PMessageMuteModeChanged(id, mode) => {
                self.conversations.set_muted(
                    &model::p2p_conversation_id(&self.account, &id),
                    mode == nim::P2PMessageMuteMode::On,
                );
            }
            nim::SettingEvent::TeamMessageMuteModeChanged(id, kind, mode) => {
                let chat = if kind == nim::TeamType::Super {
                    model::super_team_conversation_id(&self.account, &id)
                } else {
                    model::team_conversation_id(&self.account, &id)
                };
                self.conversations
                    .set_muted(&chat, mode != nim::TeamMessageMuteMode::Off);
            }
            _ => {}
        }
        Effect::Render
    }
    fn apply_message(&mut self, event: MessageEvent) -> Effect {
        let store = &mut self.messages;
        let active = store.selected().map(str::to_owned);
        let current = |id: &str| active.as_deref() == Some(id);
        match event {
            MessageEvent::ReceiveMessages(messages) => {
                self.conversations.receive_mentions(
                    &self.account,
                    active.as_deref(),
                    &messages,
                    false,
                );
                if store.apply_messages(messages) {
                    return Effect::ReadSelected;
                }
            }
            MessageEvent::SendMessage(message) => {
                store.apply_messages(vec![*message]);
            }
            MessageEvent::ReceiveMessagesModified(messages) => {
                self.conversations.receive_mentions(
                    &self.account,
                    active.as_deref(),
                    &messages,
                    true,
                );
                store.apply_messages(messages);
            }
            MessageEvent::MessageRevokeNotifications(items) => {
                for item in items {
                    let r = &item.message_refer;
                    self.conversations.recall_preview(
                        &r.conversation_id,
                        &r.message_client_id,
                        r.create_time,
                    );
                    store.recall_event(item, &self.account);
                }
                return Effect::Recall;
            }
            MessageEvent::MessageDeletedNotifications(items) => {
                for item in items {
                    let r = item.message_refer;
                    self.conversations
                        .forget_mention(&r.conversation_id, &r.message_client_id);
                    store.delete(&r.conversation_id, &r.message_client_id);
                }
            }
            MessageEvent::ClearHistoryNotifications(items) => {
                for item in items {
                    self.conversations
                        .clear_mentions(&item.conversation_id, item.delete_time);
                    self.conversations
                        .clear_recall(&item.conversation_id, item.delete_time);
                    store.clear_through(&item.conversation_id, item.delete_time);
                }
            }
            MessageEvent::MessagePinNotification(n) => {
                let r = n.pin.message_refer;
                store.set_pin(
                    &r.conversation_id,
                    &r.message_client_id,
                    n.pin_state != nim::MessagePinState::NotPinned,
                );
            }
            MessageEvent::MessageQuickCommentNotification(n) => {
                use nim::MessageQuickCommentType::{Add, Remove};
                let comment = n.quick_comment;
                let r = comment.message_refer;
                if matches!(n.operation_type, Add | Remove) {
                    store.set_comment(
                        &r.conversation_id,
                        &r.message_client_id,
                        comment.operator_id,
                        comment.index,
                        n.operation_type == Add,
                    );
                }
            }
            MessageEvent::ReceiveTeamMessageReadReceipts(items) => {
                for item in items {
                    store.update_team_receipt(item);
                }
            }
            MessageEvent::ReceiveP2PMessageReadReceipts(items) => {
                for item in items {
                    self.conversations
                        .peer_read(&item.conversation_id, item.timestamp);
                    if current(&item.conversation_id) {
                        store.mark_peer_read(item.timestamp);
                    }
                }
            }
            _ => {}
        }
        Effect::Render
    }

    fn conversation_updates(&mut self, rows: impl IntoIterator<Item = ConversationRow>) -> Effect {
        let mut exits = Vec::new();
        for row in rows {
            if row.team_departure && self.conversations.has_departed(&row.id) {
                exits.push(row.id);
            } else {
                self.conversations.upsert(row);
            }
        }
        if exits.is_empty() {
            Effect::Render
        } else {
            Effect::RemoveExitNotices(exits)
        }
    }
    fn apply_cloud(&mut self, event: nim::ConversationEvent) -> Effect {
        use nim::ConversationEvent::*;
        match event {
            SyncFinished => return Effect::ReloadCloud,
            SyncFailed(_) => return Effect::CloudSyncFailed,
            ConversationCreated(item) => {
                return self.conversation_updates([ConversationRow::from_cloud(&item)]);
            }
            ConversationChanged(items) => {
                return self.conversation_updates(items.iter().map(ConversationRow::from_cloud));
            }
            ConversationDeleted(ids) if self.delete_conversations(&ids) => {
                return Effect::ClearComposer;
            }
            _ => {}
        }
        Effect::Render
    }
    fn apply_conversation(&mut self, event: LocalConversationEvent) -> Effect {
        match event {
            LocalConversationEvent::ConversationCreated(item) => {
                return self.conversation_updates([ConversationRow::from_local(&item)]);
            }
            LocalConversationEvent::ConversationChanged(items) => {
                return self.conversation_updates(items.iter().map(ConversationRow::from_local));
            }
            LocalConversationEvent::ConversationDeleted(ids) if self.delete_conversations(&ids) => {
                return Effect::ClearComposer;
            }
            _ => {}
        }
        Effect::Render
    }

    fn apply_friend(&mut self, event: FriendEvent) -> Effect {
        let directory = &mut self.directory;
        match event {
            FriendEvent::FriendAdded(friend) | FriendEvent::FriendInfoChanged(friend) => {
                directory.upsert(ContactRow::from_friend(&friend))
            }
            FriendEvent::FriendDeleted(id, _) => directory.remove(&id, "好友"),
            FriendEvent::FriendAddApplication(request) => {
                directory.record_friend_request(request, &self.account);
            }
            FriendEvent::FriendAddRejected(mut request) => {
                request.status = nim::FriendAddApplicationStatus::Rejected;
                directory.record_friend_request(request, &self.account);
            }
            _ => return Effect::Render,
        }
        self.sync_contact_titles();
        Effect::RefreshDirectory
    }

    // The command response and TeamLeft/TeamDismissed can arrive in
    // either order. Only the first removes the persistent conversation.
    pub fn remove_team(&mut self, id: &str, kind: nim::TeamType) -> TeamRemoval {
        let chat = if kind == nim::TeamType::Super {
            model::super_team_conversation_id(self.account(), id)
        } else {
            model::team_conversation_id(self.account(), id)
        };
        self.directory.remove(id, "群组");
        let delete =
            self.conversations.mark_departed(&chat) && self.conversations.get(&chat).is_some();
        let close = self.delete_conversations(std::slice::from_ref(&chat));
        self.sync_contact_titles();
        TeamRemoval {
            chat,
            close,
            delete,
        }
    }

    fn apply_team(&mut self, event: TeamEvent) -> Effect {
        let directory = &mut self.directory;
        match event {
            TeamEvent::TeamCreated(team) | TeamEvent::TeamJoined(team) => {
                let row = ContactRow::from_team(&team);
                self.conversations
                    .mark_joined(&row.conversation_id(&self.account));
                directory.upsert(row);
            }
            TeamEvent::TeamInfoUpdated(team) if team.is_valid_team && team.is_team_effective => {
                if directory
                    .rows()
                    .iter()
                    .any(|row| row.team.is_some() && row.id == team.team_id)
                {
                    directory.upsert(ContactRow::from_team(&team));
                }
            }
            TeamEvent::TeamLeft(team, _) | TeamEvent::TeamDismissed(team) => {
                return Effect::TeamRemoved(self.remove_team(&team.team_id, team.team_type));
            }
            TeamEvent::ReceiveTeamJoinActionInfo(request) => {
                directory.record_team_request(request);
            }
            TeamEvent::TeamMemberJoined(members)
            | TeamEvent::TeamMemberLeft(members)
            | TeamEvent::TeamMemberInfoUpdated(members)
            | TeamEvent::TeamMemberKicked(_, members) => {
                if members
                    .iter()
                    .any(|m| directory.selected.as_deref() == Some(&m.team_id))
                {
                    return Effect::RefreshMembers;
                }
                if self
                    .chat_team()
                    .is_some_and(|team| members.iter().any(|m| m.team_id == team.team_id))
                {
                    return Effect::RefreshRoster;
                }
                return Effect::Render;
            }
            TeamEvent::SyncFinished => {}
            _ => return Effect::Render,
        }
        self.sync_contact_titles();
        Effect::RefreshDirectory
    }
}

#[cfg(test)]
mod departure_tests {
    use super::*;
    use nim::{
        LastMessage, LocalConversation, MessageAttachment, MessageNotificationType as Notice,
        MessageRefer, MessageTeamNotificationAttachment, MessageType,
    };

    fn conversation(notice: Notice, sender: &str, target: &str) -> LocalConversation {
        LocalConversation {
            conversation_id: model::team_conversation_id("me", "g"),
            r#type: nim::ConversationType::Team,
            last_message: Some(LastMessage {
                message_type: Some(MessageType::Notification),
                message_refer: Some(MessageRefer {
                    sender_id: sender.into(),
                    ..Default::default()
                }),
                attachment: Some(MessageAttachment::TeamNotification(Box::new(
                    MessageTeamNotificationAttachment {
                        r#type: notice,
                        target_ids: vec![target.into()],
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn membership_changes_only_remove_the_affected_account() {
        for (kind, actor, target, removed) in [
            (Notice::TeamLeave, "other", "", false),
            (Notice::TeamLeave, "me", "", true),
            (Notice::TeamKick, "owner", "other", false),
            (Notice::TeamKick, "owner", "me", true),
            (Notice::TeamDismiss, "owner", "", true),
            (Notice::TeamInvite, "owner", "me", false),
        ] {
            let local = conversation(kind, actor, target);
            let cloud = nim::Conversation {
                conversation_id: local.conversation_id.clone(),
                r#type: local.r#type,
                last_message: local.last_message.clone(),
                ..Default::default()
            };
            assert_eq!(ConversationRow::from_cloud(&cloud).team_departure, removed);
            assert_eq!(ConversationRow::from_local(&local).team_departure, removed);
        }
    }

    #[test]
    fn leave_dismiss_and_rejoin_do_not_revive_stale_conversations() {
        let mut s = RootStore::default();
        let row = ConversationRow::from_local(&conversation(Notice::TeamInvite, "owner", "me"));
        let chat = row.id.clone();
        let other = model::p2p_conversation_id("me", "g");
        let team = nim::Team {
            team_id: "g".into(),
            ..Default::default()
        };
        s.login(crate::sdk::LoginResult {
            account: "me".into(),
            conversations: vec![
                row.clone(),
                ConversationRow {
                    id: other.clone(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
        s.apply_team(TeamEvent::TeamJoined(team.clone()));
        s.messages.select(chat.clone());
        let Effect::TeamRemoved(first) = s.apply_team(TeamEvent::TeamLeft(team.clone(), false))
        else {
            panic!()
        };
        assert!(first.close && first.delete);
        assert!(!s.remove_team("g", nim::TeamType::Normal).delete);
        assert!(s.messages.selected().is_none() && s.conversations.get(&chat).is_none());
        s.conversations.upsert(row.clone());
        assert!(s.conversations.get(&chat).is_none());
        let delayed = conversation(Notice::TeamLeave, "me", "");
        let effect = s.apply_conversation(LocalConversationEvent::ConversationChanged(vec![
            delayed.clone(),
        ]));
        assert!(matches!(effect,Effect::RemoveExitNotices(ids) if ids==[chat.clone()]));
        s.apply_team(TeamEvent::TeamJoined(team.clone()));
        s.conversations.upsert(row);
        assert!(s.conversations.get(&chat).is_some());
        s.messages.select(other.clone());
        let Effect::TeamRemoved(removed) = s.apply_team(TeamEvent::TeamDismissed(team)) else {
            panic!()
        };
        assert!(!removed.close && removed.delete);
        assert_eq!(s.messages.selected(), Some(other.as_str()));
        s.login(crate::sdk::LoginResult {
            account: "me".into(),
            conversations: vec![ConversationRow::from_local(&delayed)],
            ..Default::default()
        });
        assert!(s.conversations.get(&chat).is_none());
    }
}
