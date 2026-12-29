mod indicators;
use crate::{model::ConversationRow, sdk::ConversationMode};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct ConversationStore {
    pub(super) mode: ConversationMode,
    indicators: indicators::Indicators,
    recalled_preview: HashMap<String, (String, u64)>,
    revision: u64,
    rows: Vec<ConversationRow>,
    contact_titles: HashMap<String, String>,
    // Ignore late conversation changes from the SDK after a confirmed exit.
    departed: HashSet<String>,
    groups: Vec<nim::ConversationGroup>,
    group_members: HashMap<String, HashSet<String>>,
    group_revision: u64,
    selected_group: Option<String>,
}

impl ConversationStore {
    /// A leave notification can recreate a conversation after the first delete.
    /// Recheck the last message before removing a late notice. Never clear history.
    pub async fn remove_departed(
        mode: ConversationMode,
        id: &str,
        notice_only: bool,
    ) -> nim::Result<()> {
        macro_rules! remove {
            ($service:expr,$convert:ident) => {{
                let service = $service?;
                if !notice_only
                    || ConversationRow::$convert(&service.get_conversation(id).await?)
                        .team_departure
                {
                    service.delete_conversation(id, false).await
                } else {
                    Ok(())
                }
            }};
        }
        let result = async {
            match mode {
                ConversationMode::Local => {
                    remove!(Client::local_conversation_service(), from_local)
                }
                ConversationMode::Cloud => remove!(Client::conversation_service(), from_cloud),
            }
        }
        .await;
        match result {
            Err(e)
                if e.code == nim::ErrorCode::ConversationNotExist as u32
                    || e.code == nim::ErrorCode::ResourceNotExist as u32 =>
            {
                Ok(())
            }
            other => other,
        }
    }

    pub fn mode(&self) -> ConversationMode {
        self.mode
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn apply_snapshot(&mut self, revision: u64, rows: Vec<ConversationRow>) -> bool {
        if self.revision != revision {
            return false;
        }
        self.replace(rows.into_iter());
        true
    }
    fn sort(&mut self) {
        self.revision += 1;
        self.rows
            .sort_by_key(|row| std::cmp::Reverse((row.pinned, row.updated_at)));
    }

    pub fn recall_preview(&mut self, chat: &str, id: &str, time: u64) {
        self.forget_mention(chat, id);
        if id.is_empty() {
            return;
        }
        let Some(row) = self.rows.iter_mut().find(|row| row.id == chat) else {
            return;
        };
        // Local SDKs can publish the preceding message immediately after a recall.
        // Keep the notice through such a refresh but never hide a newer message.
        let at = if row.last_message_id.as_deref() == Some(id) {
            row.last_time.max(time)
        } else {
            time
        };
        if Self::apply_recall(row, id, at) {
            self.recalled_preview.insert(chat.into(), (id.into(), at));
            self.revision += 1;
        }
    }

    fn apply_recall(row: &mut ConversationRow, id: &str, at: u64) -> bool {
        if row.last_message_id.as_deref() != Some(id)
            && (at == 0
                || row.last_time > at
                || (row.last_time == at && row.last_message_id.is_some()))
        {
            return false;
        }
        row.last_message_id = Some(id.into());
        row.last_time = at;
        row.subtitle = "撤回了一条消息".into();
        row.subtitle_is_label = true;
        row.outgoing_receipt = false;
        row.last_mention = None;
        true
    }

    pub(super) fn clear_recall(&mut self, chat: &str, time: u64) {
        if self
            .recalled_preview
            .get(chat)
            .is_some_and(|(_, t)| *t <= time)
        {
            self.recalled_preview.remove(chat);
            if let Some(row) = self
                .rows
                .iter_mut()
                .find(|row| row.id == chat && row.last_time <= time)
            {
                row.subtitle.clear();
                row.last_time = 0;
                row.last_message_id = None;
                self.revision += 1;
            }
        }
    }

    pub fn replace(&mut self, rows: impl Iterator<Item = ConversationRow>) {
        self.rows = rows
            .filter(|row| !row.team_departure && !self.departed.contains(&row.id))
            .map(|mut r| {
                if let Some((id, at)) = self.recalled_preview.get(&r.id)
                    && !Self::apply_recall(&mut r, id, *at)
                {
                    self.recalled_preview.remove(&r.id);
                }
                if let Some(title) = self.contact_titles.get(&r.id) {
                    r.title.clone_from(title);
                }
                r
            })
            .collect();
        for row in &self.rows {
            self.indicators.apply(row);
        }
        self.sort();
    }

    pub(super) fn mark_departed(&mut self, chat: &str) -> bool {
        self.departed.insert(chat.to_owned())
    }

    pub fn has_departed(&self, chat: &str) -> bool {
        self.departed.contains(chat)
    }

    pub fn mark_joined(&mut self, chat: &str) {
        self.departed.remove(chat);
    }

    pub fn upsert(&mut self, mut item: ConversationRow) {
        if item.team_departure || self.departed.contains(&item.id) {
            return;
        }
        if let Some((id, at)) = self.recalled_preview.get(&item.id)
            && !Self::apply_recall(&mut item, id, *at)
        {
            self.recalled_preview.remove(&item.id);
        }
        if let Some(title) = self.contact_titles.get(&item.id) {
            item.title.clone_from(title);
        }
        self.indicators.apply(&item);
        if let Some(old) = self.rows.iter_mut().find(|row| row.id == item.id) {
            *old = item;
        } else {
            self.rows.push(item);
        }
        self.sort();
    }

    pub fn set_pinned(&mut self, id: &str, pinned: bool) {
        if let Some(row) = self.rows.iter_mut().find(|row| row.id == id) {
            row.pinned = pinned;
            self.sort();
        }
    }
    pub fn set_muted(&mut self, id: &str, muted: bool) {
        if let Some(row) = self.rows.iter_mut().find(|row| row.id == id) {
            self.revision += 1;
            row.muted = muted;
        }
    }
    pub fn mark_read(&mut self, id: &str) {
        if let Some(row) = self.rows.iter_mut().find(|row| row.id == id) {
            self.revision += 1;
            row.unread = 0;
            self.indicators.mark_read(id, row.last_time);
        }
    }
    pub fn delete(&mut self, ids: &[String]) {
        self.revision += 1;
        self.group_revision += 1;
        self.indicators.delete(ids);
        self.recalled_preview.retain(|id, _| !ids.contains(id));
        self.rows.retain(|row| !ids.contains(&row.id));
        for members in self.group_members.values_mut() {
            members.retain(|id| !ids.contains(id));
        }
    }
}

use crate::model::parse_conversation_id;
use nim::{
    Client, ConversationGroup, ConversationGroupEvent, ConversationType, P2PMessageMuteMode,
    TeamMessageMuteMode, TeamType,
};

#[derive(Clone, Copy)]
pub enum ConversationAction {
    Pin(bool),
    Mute(bool),
    Read,
    Delete,
}

impl ConversationAction {
    pub async fn execute(self, mode: ConversationMode, id: &str) -> Result<(), String> {
        macro_rules! invoke {
            ($method:ident $(,$arg:expr)*)=> {
                match mode {
                    ConversationMode::Local=>Client::local_conversation_service().map_err(|e|e.to_string())?.$method(id $(,$arg)*).await,
                    ConversationMode::Cloud=>Client::conversation_service().map_err(|e|e.to_string())?.$method(id $(,$arg)*).await,
                }
            };
        }
        match self {
            Self::Pin(on) => invoke!(stick_top_conversation, on),
            Self::Read => invoke!(mark_conversation_read).map(|_| ()),
            Self::Delete => invoke!(delete_conversation, false),
            Self::Mute(on) => {
                let service = Client::setting_service().map_err(|e| e.to_string())?;
                match parse_conversation_id(id) {
                    Some((ConversationType::P2P, target)) => {
                        service
                            .set_p2p_message_mute_mode(
                                target,
                                if on {
                                    P2PMessageMuteMode::On
                                } else {
                                    P2PMessageMuteMode::Off
                                },
                            )
                            .await
                    }
                    Some((
                        kind @ (ConversationType::Team | ConversationType::SuperTeam),
                        target,
                    )) => {
                        let team = if kind == ConversationType::Team {
                            TeamType::Normal
                        } else {
                            TeamType::Super
                        };
                        service
                            .set_team_message_mute_mode(
                                target,
                                team,
                                if on {
                                    TeamMessageMuteMode::On
                                } else {
                                    TeamMessageMuteMode::Off
                                },
                            )
                            .await
                    }
                    _ => return Err("无法识别会话类型".into()),
                }
            }
        }
        .map_err(|e| e.to_string())
    }
}

impl super::RootStore {
    pub fn complete_conversation_action(&mut self, id: String, action: ConversationAction) -> bool {
        match action {
            ConversationAction::Pin(on) => self.conversations.set_pinned(&id, on),
            ConversationAction::Mute(on) => self.conversations.set_muted(&id, on),
            ConversationAction::Read => self.conversations.mark_read(&id),
            ConversationAction::Delete => return self.delete_conversations(&[id]),
        }
        false
    }
}

impl ConversationStore {
    pub fn rows(&self) -> &[ConversationRow] {
        &self.rows
    }
    pub fn get(&self, id: &str) -> Option<&ConversationRow> {
        self.rows.iter().find(|row| row.id == id)
    }
    fn matching(&self, keyword: &str) -> impl Iterator<Item = (usize, &ConversationRow)> {
        let keyword = keyword.trim();
        let members = self
            .selected_group
            .as_ref()
            .map(|group| self.group_members.get(group));
        self.rows.iter().enumerate().filter(move |(_, row)| {
            (keyword.is_empty() || row.title.contains(keyword) || row.subtitle.contains(keyword))
                && members.is_none_or(|group| group.is_some_and(|set| set.contains(&row.id)))
        })
    }

    pub fn filtered(&self, keyword: &str) -> Vec<&ConversationRow> {
        self.matching(keyword).map(|(_, row)| row).collect()
    }

    /// None denotes the identity mapping. An unloaded group has no visible rows.
    pub fn group_indices(&self) -> Option<Vec<usize>> {
        self.selected_group.as_ref()?;
        Some(self.matching("").map(|(index, _)| index).collect())
    }

    pub async fn open(
        mode: ConversationMode,
        id: &str,
        account_id: &str,
        title: String,
    ) -> nim::Result<ConversationRow> {
        let mut row = match mode {
            ConversationMode::Local => ConversationRow::from_local(
                &Client::local_conversation_service()?
                    .create_conversation(id)
                    .await?,
            ),
            ConversationMode::Cloud => ConversationRow::from_cloud(
                &Client::conversation_service()?
                    .create_conversation(id)
                    .await?,
            ),
        };
        if row.title == account_id {
            row.title = title;
        }
        Ok(row)
    }

    pub fn groups(&self) -> &[ConversationGroup] {
        &self.groups
    }
    pub fn selected_group(&self) -> Option<&str> {
        self.selected_group.as_deref()
    }
    pub fn select_group(&mut self, group: Option<String>) {
        self.selected_group = group;
    }
    pub fn group_revision(&self) -> u64 {
        self.group_revision
    }
    pub async fn load_groups() -> nim::Result<Vec<ConversationGroup>> {
        Client::conversation_group_service()?
            .get_conversation_group_list()
            .await
    }
    pub fn replace_groups(&mut self, revision: u64, groups: Vec<ConversationGroup>) -> bool {
        if revision != self.group_revision {
            return false;
        }
        self.groups = groups;
        self.group_members
            .retain(|id, _| self.groups.iter().any(|g| &g.group_id == id));
        if self
            .selected_group
            .as_ref()
            .is_some_and(|id| !self.groups.iter().any(|g| &g.group_id == id))
        {
            self.selected_group = None;
        }
        true
    }

    // Membership is paged independently of the current list filter.
    pub async fn load_group_members(id: String) -> nim::Result<HashSet<String>> {
        let service = Client::conversation_service()?;
        let options = nim::ConversationOption {
            conversation_group_ids: Some(vec![id]),
            ..Default::default()
        };
        let mut result = HashSet::new();
        let mut offset = 0;
        loop {
            let page = service
                .get_conversation_list_by_option(offset, 100, &options)
                .await?;
            result.extend(
                page.conversation_list
                    .into_iter()
                    .map(|c| c.conversation_id),
            );
            if page.finished || page.offset == offset {
                break;
            }
            offset = page.offset;
        }
        Ok(result)
    }
    pub fn accept_group_members(
        &mut self,
        id: String,
        revision: u64,
        members: HashSet<String>,
    ) -> bool {
        if revision != self.group_revision || self.selected_group.as_ref() != Some(&id) {
            return false;
        }
        self.group_members.insert(id, members);
        true
    }
    pub fn upsert_group(&mut self, group: ConversationGroup) {
        self.group_revision += 1;
        if let Some(old) = self
            .groups
            .iter_mut()
            .find(|g| g.group_id == group.group_id)
        {
            *old = group;
        } else {
            self.groups.push(group);
        }
    }
    pub fn remove_group(&mut self, id: &str) {
        self.group_revision += 1;
        self.groups.retain(|g| g.group_id != id);
        self.group_members.remove(id);
        if self.selected_group() == Some(id) {
            self.select_group(None);
        }
    }
    pub fn set_membership(&mut self, group: &str, id: String, added: bool) {
        self.group_revision += 1;
        let members = self.group_members.entry(group.to_owned()).or_default();
        if added {
            members.insert(id);
        } else {
            members.remove(&id);
        }
    }
    pub fn apply_group(&mut self, event: ConversationGroupEvent) {
        use ConversationGroupEvent::*;
        match event {
            ConversationGroupCreated(group) | ConversationGroupChanged(group) => {
                self.upsert_group(group)
            }
            ConversationGroupDeleted(id) => self.remove_group(&id),
            ConversationsAddedToGroup(group, items) => {
                for row in items {
                    self.set_membership(&group, row.conversation_id, true);
                }
            }
            ConversationsRemovedFromGroup(group, items) => {
                for id in items {
                    self.set_membership(&group, id, false);
                }
            }
            _ => {}
        }
    }
    pub async fn create_group(
        name: String,
        ids: Vec<String>,
    ) -> nim::Result<(nim::ConversationGroupResult, Vec<String>)> {
        let result = Client::conversation_group_service()?
            .create_conversation_group(&name, None, &ids)
            .await?;
        Ok((result, ids))
    }
    pub fn group_created(
        &mut self,
        result: nim::ConversationGroupResult,
        mut ids: Vec<String>,
    ) -> bool {
        ids.retain(|id| {
            !result
                .failed_list
                .iter()
                .any(|item| &item.conversation_id == id)
        });
        let id = result.group.group_id.clone();
        self.upsert_group(result.group);
        self.group_members
            .entry(id.clone())
            .or_default()
            .extend(ids);
        self.select_group(Some(id));
        result.failed_list.is_empty()
    }
    pub async fn delete_group(id: &str) -> nim::Result<()> {
        Client::conversation_group_service()?
            .delete_conversation_group(id)
            .await
    }
    pub async fn update_membership(group: &str, id: &str, add: bool) -> nim::Result<()> {
        let service = Client::conversation_group_service()?;
        let ids = [id.to_owned()];
        let failed = if add {
            service.add_conversations_to_group(group, &ids).await?
        } else {
            service.remove_conversations_from_group(group, &ids).await?
        };
        if let Some(item) = failed.into_iter().next() {
            return Err(item.error);
        }
        Ok(())
    }
}

impl super::RootStore {
    pub fn set_alias(&mut self, id: &str, alias: String) {
        self.directory.set_alias(id, alias);
        self.sync_contact_titles();
    }

    pub fn sync_contact_titles(&mut self) {
        let account = self.account();
        let titles: HashMap<_, _> = self
            .directory
            .rows()
            .iter()
            .filter(|r| matches!(r.kind.as_str(), "好友" | "群组"))
            .map(|r| (r.conversation_id(account), r.title.clone()))
            .collect();
        for row in &mut self.conversations.rows {
            if let Some(title) = titles.get(&row.id) {
                row.title.clone_from(title);
            } else if self.conversations.contact_titles.contains_key(&row.id)
                && let Some((nim::ConversationType::P2P, id)) =
                    crate::model::parse_conversation_id(&row.id)
            {
                row.title = self
                    .directory
                    .profile(id)
                    .and_then(|u| u.name.clone())
                    .unwrap_or_else(|| id.to_owned());
            }
        }
        self.conversations.contact_titles = titles;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        sdk,
        store::{
            RootStore,
            events::{Effect, Event},
        },
    };
    #[test]
    fn preferences_are_scoped_and_session_mode_only_changes_at_login() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        let prefs = sdk::Preferences {
            conversations: ConversationMode::Cloud,
            team_managers: false,
            cloud_search: true,
        };
        prefs.save(dir, "app", "alice").unwrap();
        assert_eq!(sdk::Preferences::load(dir, "app", "alice"), prefs);
        assert_eq!(
            sdk::Preferences::load(dir, "other", "alice"),
            sdk::Preferences::default()
        );
        assert_eq!(
            sdk::Preferences::load(dir, "app", "bob"),
            sdk::Preferences::default()
        );
        let mut store = RootStore::default();
        let id = "alice|1|bob".to_string();
        let changed = || {
            Event::Cloud(nim::ConversationEvent::ConversationChanged(vec![
                nim::Conversation {
                    name: Some("乙".into()),
                    conversation_id: id.clone(),
                    stick_top: true,
                    unread_count: 3,
                    ..Default::default()
                },
            ]))
        };
        store.apply(changed());
        assert!(store.conversations.rows().is_empty());
        store.login(sdk::LoginResult {
            account: "alice".into(),
            preferences: prefs,
            ..Default::default()
        });
        assert!(store.settings.cloud_search());
        store.settings.preferences.conversations = ConversationMode::Local;
        assert_eq!(store.conversations.mode(), ConversationMode::Cloud);
        let revision = store.conversations.revision();
        store.apply(changed());
        assert!(!store.conversations.apply_snapshot(revision, vec![]));
        store.apply(Event::Conversation(
            nim::LocalConversationEvent::ConversationDeleted(vec![id.clone()]),
        ));
        let row = store.conversations.get(&id).unwrap();
        assert_eq!(
            (row.title.as_str(), row.pinned, row.unread),
            ("乙", true, 3)
        );
        store.messages.select(id.clone());
        assert!(matches!(
            store.apply(Event::Cloud(nim::ConversationEvent::ConversationDeleted(
                vec![id]
            ))),
            Effect::ClearComposer
        ));
        assert!(store.messages.selected().is_none());
        assert!(store.conversations.rows().is_empty());
    }
}
