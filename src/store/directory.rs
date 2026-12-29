mod requests;
use crate::model::{self, ContactRow, friend_request_key, team_request_key};
use nim::{FriendAddApplication, Team, TeamJoinActionInfo, TeamMember};
use std::collections::{HashMap, HashSet};

/// Friends, groups, robots and pending requests share one sorted address book.
/// Preserve the previous result for any service that failed during a refresh.
#[derive(Default)]
pub struct ContactStore {
    responding: HashSet<String>,
    reads: requests::ReadState,
    profiles: HashMap<String, nim::User>,
    // Metadata for validation messages is not proof of team membership.
    request_names: HashMap<String, String>,
    loading_names: HashSet<String>,
    friends_loaded: bool,
    pub(super) rows: Vec<ContactRow>,
    pub(super) selected: Option<String>,
    pub(super) friend_requests: Vec<FriendAddApplication>,
    pub(super) team_requests: Vec<TeamJoinActionInfo>,
    block_list: Vec<String>,
    members: Vec<TeamMember>,
    revision: u64,
    member_revision: u64,
    block_revision: u64,
    // Record only IDs touched while the SDK builds a multi-service snapshot.
    changed: Option<HashMap<String, HashSet<String>>>,
}

impl ContactStore {
    pub fn profile(&self, id: &str) -> Option<&nim::User> {
        self.profiles.get(id)
    }
    pub fn update_profile(&mut self, user: nim::User) {
        if !user.account_id.is_empty()
            && self
                .profiles
                .get(&user.account_id)
                .is_none_or(|u| u.update_time <= user.update_time)
        {
            self.profiles.insert(user.account_id.clone(), user);
        }
    }
    pub fn rows(&self) -> &[ContactRow] {
        &self.rows
    }
    pub fn members(&self) -> &[TeamMember] {
        &self.members
    }
    pub fn friend_requests(&self) -> &[FriendAddApplication] {
        &self.friend_requests
    }
    pub fn team_requests(&self) -> &[TeamJoinActionInfo] {
        &self.team_requests
    }
    pub fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }
    pub fn block_list(&self) -> &[String] {
        &self.block_list
    }
    pub fn block_revision(&self) -> u64 {
        self.block_revision
    }
    pub async fn load_block_list() -> nim::Result<Vec<String>> {
        nim::Client::user_service()?.get_block_list().await
    }
    pub fn accept_block_list(&mut self, revision: u64, list: Vec<String>) -> bool {
        if self.block_revision != revision {
            return false;
        }
        self.block_list = list;
        true
    }
    pub async fn change_block(id: &str, blocked: bool) -> nim::Result<()> {
        let service = nim::Client::user_service()?;
        if blocked {
            service.add_user_to_block_list(id).await
        } else {
            service.remove_user_from_block_list(id).await
        }
    }
    pub fn set_blocked(&mut self, id: String, blocked: bool) {
        self.block_revision += 1;
        self.block_list.retain(|s| s != &id);
        if blocked {
            self.block_list.push(id);
        }
    }
    pub fn apply_members(&mut self, id: &str, revision: u64, members: Vec<TeamMember>) {
        if self.accepts_members(id, revision) {
            self.members = members;
            self.members.sort_by_key(|m| {
                (
                    match m.member_role {
                        Some(nim::TeamMemberRole::Owner) => 0,
                        Some(nim::TeamMemberRole::Manager) => 1,
                        _ => 2,
                    },
                    m.join_time.unwrap_or_default(),
                )
            });
        }
    }
    fn record_change(&mut self, kind: &str, id: &str) {
        if let Some(changes) = &mut self.changed {
            changes.entry(kind.into()).or_default().insert(id.into());
        }
    }
    pub fn set_alias(&mut self, id: &str, alias: String) {
        self.record_change("好友", id);
        if let Some(row) = self
            .rows
            .iter_mut()
            .find(|row| row.kind == "好友" && row.id == id)
        {
            row.title = if alias.is_empty() {
                row.nickname
                    .clone()
                    .filter(|name| !name.trim().is_empty())
                    .unwrap_or_else(|| row.id.clone())
            } else {
                alias.clone()
            };
            row.alias = alias;
            self.sort();
        }
    }
    pub fn begin_refresh(&mut self) -> u64 {
        self.revision += 1;
        self.changed = Some(HashMap::new());
        self.revision
    }
    pub fn apply_snapshot(
        &mut self,
        revision: u64,
        mut snapshot: crate::sdk::ContactsSnapshot,
    ) -> bool {
        if revision != self.revision {
            return false;
        }
        let Some(changed) = self.changed.take() else {
            return false;
        };
        self.friends_loaded |= !snapshot.unavailable.contains(&"好友");
        // Merge live events and terminal request states into both the visible list
        // and its action records. An older snapshot must never re-enable a response.
        let incoming: HashMap<_, _> = snapshot
            .rows
            .iter()
            .filter(|r| r.request_team.is_some() || r.kind == "好友申请")
            .map(|r| (r.id.as_str(), (r.activity_time, r.request_status)))
            .collect();
        let mut keep = HashSet::new();
        for row in &self.rows {
            if row.request_team.is_none() && row.kind != "好友申请" {
                continue;
            }
            let newer = match incoming.get(row.id.as_str()) {
                Some(&(time, status)) => {
                    row.activity_time > time
                        || row.activity_time == time
                            && row.request_status.is_some()
                            && status.is_none()
                }
                None => row.request_status.is_some(),
            };
            if newer
                || snapshot.unavailable.contains(&row.kind.as_str())
                || changed
                    .get(&row.kind)
                    .is_some_and(|ids| ids.contains(&row.id))
            {
                keep.insert(row.id.clone());
            }
        }
        let preserve = |r: &ContactRow| {
            keep.contains(&r.id)
                || snapshot.unavailable.contains(&r.kind.as_str())
                || changed.get(&r.kind).is_some_and(|ids| ids.contains(&r.id))
        };
        snapshot.rows.retain(|r| !preserve(r));
        snapshot.rows.extend(self.rows.drain(..).filter(preserve));
        snapshot.friend_requests.retain(|r| {
            !snapshot.unavailable.contains(&"好友申请") && !keep.contains(&friend_request_key(r))
        });
        snapshot.friend_requests.extend(
            self.friend_requests
                .drain(..)
                .filter(|r| keep.contains(&friend_request_key(r))),
        );
        snapshot.team_requests.retain(|r| {
            !snapshot.unavailable.contains(&"群申请")
                && !snapshot.unavailable.contains(&"群邀请")
                && !keep.contains(&team_request_key(r))
        });
        snapshot.team_requests.extend(
            self.team_requests
                .drain(..)
                .filter(|r| keep.contains(&team_request_key(r))),
        );
        self.friend_requests = snapshot.friend_requests;
        self.team_requests = snapshot.team_requests;
        self.merge_read_flags();
        self.rows = snapshot.rows;
        self.sort();
        if let Some(id) = &self.selected
            && !self.rows.iter().any(|c| c.id == *id)
            && !self.block_list.contains(id)
        {
            self.select(None);
        }
        true
    }
    pub fn begin_request_names(&mut self) -> Vec<(nim::TeamType, Vec<String>)> {
        let mut batches = Vec::new();
        for kind in [nim::TeamType::Normal, nim::TeamType::Super] {
            let ids: Vec<_> = self
                .team_requests
                .iter()
                .filter(|r| {
                    r.team_type == kind
                        && !r.team_id.is_empty()
                        && !self.request_names.contains_key(&r.team_id)
                        && self.loading_names.insert(r.team_id.clone())
                })
                .map(|r| r.team_id.clone())
                .collect();
            for chunk in ids.chunks(50) {
                batches.push((kind, chunk.to_vec()));
            }
        }
        batches
    }

    pub fn finish_request_names(&mut self, ids: &[String], teams: Vec<Team>) {
        for id in ids {
            self.loading_names.remove(id);
        }
        for t in teams {
            if ids.contains(&t.team_id) && !t.name.trim().is_empty() {
                self.request_names.entry(t.team_id).or_insert(t.name);
            }
        }
        self.sort();
    }

    fn sort(&mut self) {
        for c in self.rows.iter().filter(|c| c.team.is_some()) {
            self.request_names.insert(c.id.clone(), c.title.clone());
        }
        for row in &mut self.rows {
            if let Some(id) = &row.request_team
                && let Some(name) = self.request_names.get(id)
            {
                row.title = name.clone();
            }
        }
        self.rows.sort_by_cached_key(|c| {
            let kind = match c.kind.as_str() {
                "群邀请" | "群申请" | "好友申请" => "验证消息",
                other => other,
            };
            (
                kind.to_owned(),
                std::cmp::Reverse(c.activity_time),
                c.title.to_lowercase(),
            )
        });
    }

    pub fn start_response(&mut self, id: String) -> bool {
        self.responding.insert(id)
    }
    pub fn finish_response(&mut self, id: &str) {
        self.responding.remove(id);
    }
    pub fn pending_count(&self, me: &str) -> usize {
        self.friend_requests
            .iter()
            .filter(|r| {
                r.recipient_account_id == me && r.status == nim::FriendAddApplicationStatus::Init
            })
            .count()
            + self
                .team_requests
                .iter()
                .filter(|r| model::incoming_team_request(r, me))
                .count()
    }

    pub fn select(&mut self, id: Option<String>) {
        self.member_revision += 1;
        self.selected = id;
        self.members.clear();
    }
    pub fn begin_members(&mut self) -> u64 {
        self.member_revision += 1;
        self.member_revision
    }
    pub fn accepts_members(&self, id: &str, revision: u64) -> bool {
        self.selected.as_deref() == Some(id) && revision == self.member_revision
    }
    pub fn upsert(&mut self, row: ContactRow) {
        self.record_change(&row.kind, &row.id);
        if let Some(old) = self
            .rows
            .iter_mut()
            .find(|r| r.id == row.id && r.kind == row.kind)
        {
            *old = row;
        } else {
            self.rows.push(row);
        }
        self.sort();
    }
    pub fn remove(&mut self, id: &str, kind: &str) {
        self.record_change(kind, id);
        self.rows.retain(|c| c.id != id || c.kind != kind);
        if self.selected.as_deref() == Some(id) {
            self.select(None);
        }
    }
    pub fn friend(&self, account: &str) -> Option<&ContactRow> {
        self.rows
            .iter()
            .find(|c| c.kind == "好友" && c.id == account)
    }
    pub fn selected_team(&self) -> Option<&Team> {
        let id = self.selected.as_ref()?;
        self.rows
            .iter()
            .find(|c| &c.id == id && c.team.is_some())?
            .team
            .as_ref()
    }
    pub fn friend_request(&self, me: &str) -> Option<FriendAddApplication> {
        let selected = self.selected.as_deref()?;
        self.friend_requests
            .iter()
            .find(|r| {
                friend_request_key(r) == selected
                    && r.recipient_account_id == me
                    && r.status == nim::FriendAddApplicationStatus::Init
            })
            .cloned()
    }
    pub fn team_request(&self, me: &str) -> Option<TeamJoinActionInfo> {
        let selected = self.selected.as_deref()?;
        self.team_requests
            .iter()
            .find(|r| team_request_key(r) == selected && model::incoming_team_request(r, me))
            .cloned()
    }
    pub fn record_friend_request(&mut self, request: FriendAddApplication, me: &str) {
        let row = ContactRow::from_friend_request(&request, me);
        if self.stale_request(&row) {
            return;
        }
        self.friend_requests
            .retain(|item| friend_request_key(item) != row.id);
        self.friend_requests.push(request);
        self.merge_read_flags();
        self.upsert(row);
    }
    pub fn record_team_request(&mut self, request: TeamJoinActionInfo) {
        let row = ContactRow::from_team_join_action(&request);
        if self.stale_request(&row) {
            return;
        }
        self.team_requests
            .retain(|item| team_request_key(item) != row.id);
        self.team_requests.push(request);
        self.merge_read_flags();
        self.upsert(row);
    }
    fn stale_request(&self, row: &ContactRow) -> bool {
        self.rows.iter().any(|r| {
            r.id == row.id
                && (r.activity_time > row.activity_time
                    || (r.activity_time == row.activity_time
                        && r.request_status.is_some()
                        && row.request_status.is_none()))
        })
    }
}

impl super::RootStore {
    pub fn stranger(&self) -> Option<&str> {
        let chat = self.messages.selected()?;
        let (kind, id) = model::parse_conversation_id(chat)?;
        if !self.directory.friends_loaded
            || kind != nim::ConversationType::P2P
            || id == self.account()
            || self.robots.loading()
            || self.robots.for_chat(chat).is_some()
            || self
                .directory
                .rows()
                .iter()
                .any(|r| r.id == id && matches!(r.kind.as_str(), "好友" | "机器人"))
        {
            return None;
        }
        Some(
            self.directory
                .profile(id)
                .and_then(|user| user.name.as_deref())
                .or_else(|| self.conversations.get(chat).map(|row| row.title.as_str()))
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(id),
        )
    }
}

impl ContactStore {
    /// Keep the display order used by the desktop search modal. A conversation
    /// can be addressed by its original nickname even when it has an alias.
    pub fn search_sections(&self, query: &str) -> [(&'static str, Vec<&ContactRow>); 3] {
        let q = query.trim().to_lowercase();
        let mut groups = [
            ("好友", Vec::new()),
            ("讨论组", Vec::new()),
            ("群聊", Vec::new()),
        ];
        for r in &self.rows {
            let group = match r.kind.as_str() {
                "好友" if !self.block_list.contains(&r.id) => 0,
                "群组" if r.team.is_some() => {
                    if r.is_discussion() {
                        1
                    } else {
                        2
                    }
                }
                _ => continue,
            };
            if q.is_empty()
                || [&r.id, &r.title, &r.alias]
                    .into_iter()
                    .any(|field| field.to_lowercase().contains(&q))
                || r.nickname
                    .as_ref()
                    .is_some_and(|name| name.to_lowercase().contains(&q))
            {
                groups[group].1.push(r);
            }
        }
        groups
    }
}
