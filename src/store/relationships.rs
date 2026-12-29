//! Directory commands use immutable IDs captured before the SDK call. The UI
//! may have moved to another contact when a response arrives.
use super::ContactStore;
use crate::model::{ContactRow, ContactSection};
use nim::{Client, FriendAddApplication, Team, TeamJoinActionInfo, TeamJoinActionType, TeamType};

pub enum Application {
    Friend(FriendAddApplication),
    Team(TeamJoinActionInfo),
}

impl Application {
    pub fn greeting_target(&self, me: &str) -> Option<String> {
        let Self::Friend(request) = self else {
            return None;
        };
        let other = &request.applicant_account_id;
        (request.recipient_account_id == me
            && !me.is_empty()
            && !other.is_empty()
            && other != me
            && request.status == nim::FriendAddApplicationStatus::Init)
            .then(|| crate::model::p2p_conversation_id(me, other))
    }
    pub async fn greet(chat: &str, text: &str) -> nim::Result<nim::Message> {
        let msg = nim::Message::text(text)?;
        Ok(Client::message_service()?
            .send_message(&msg, chat, &super::messages::send_params(), None)
            .await?
            .message)
    }
    pub async fn respond(&self, accept: bool) -> nim::Result<()> {
        match self {
            Self::Friend(request) => {
                let service = Client::friend_service()?;
                if accept {
                    service.accept_add_application(request).await
                } else {
                    service
                        .reject_add_application(request, "暂不方便添加")
                        .await
                }
            }
            Self::Team(request) => {
                let service = Client::team_service()?;
                match (
                    request.action_type == TeamJoinActionType::Invitation,
                    accept,
                ) {
                    (true, true) => service.accept_invitation(request).await.map(|_| ()),
                    (false, true) => service.accept_join_application(request).await,
                    (true, false) => service.reject_invitation(request, "已拒绝").await,
                    (false, false) => service.reject_join_application(request, "已拒绝").await,
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
pub enum MemberAction {
    Invite,
    SetNick,
}

pub struct MemberRequest {
    pub team: String,
    kind: TeamType,
    pub value: String,
    pub action: MemberAction,
}
impl MemberRequest {
    pub async fn execute(&self) -> Result<(), String> {
        let service = Client::team_service().map_err(|e| e.to_string())?;
        let ids = std::slice::from_ref(&self.value);
        match self.action {
            MemberAction::Invite => {
                let failed = service
                    .invite_member(&self.team, self.kind, ids, "来自 Rune UIKit 的邀请")
                    .await
                    .map_err(|e| e.to_string())?;
                if !failed.is_empty() {
                    return Err(format!("邀请失败：{}", failed.join("、")));
                }
                Ok(())
            }
            MemberAction::SetNick => {
                service
                    .update_self_team_member_info(
                        &self.team,
                        self.kind,
                        &nim::UpdateSelfMemberInfoParams {
                            team_nick: Some(self.value.clone()),
                            ..Default::default()
                        },
                    )
                    .await
            }
        }
        .map_err(|e| e.to_string())
    }
}

impl ContactStore {
    pub fn filtered(&self, section: ContactSection, query: &str) -> Vec<ContactRow> {
        let query = query.trim().to_lowercase();
        let matches = |row: &ContactRow| {
            query.is_empty()
                || [&row.title, &row.id, &row.subtitle]
                    .iter()
                    .any(|v| v.to_lowercase().contains(&query))
        };
        if section == ContactSection::Blacklist {
            return self
                .block_list()
                .iter()
                .map(|id| ContactRow {
                    id: id.clone(),
                    title: id.clone(),
                    subtitle: "已加入黑名单".into(),
                    kind: "黑名单".into(),
                    ..Default::default()
                })
                .filter(matches)
                .collect();
        }
        self.rows()
            .iter()
            .filter(|row| {
                let inside = match section {
                    ContactSection::Requests => {
                        matches!(row.kind.as_str(), "好友申请" | "群申请" | "群邀请")
                    }
                    ContactSection::Friends => row.kind == "好友",
                    ContactSection::Groups => row.kind == "群组",
                    ContactSection::Robots => row.kind == "机器人",
                    _ => false,
                };
                inside && matches(row)
            })
            .cloned()
            .collect()
    }

    pub fn member_request(&self, value: &str, action: MemberAction) -> Option<MemberRequest> {
        let team = self.selected_team()?;
        let value = value.trim();
        if value.is_empty() && !matches!(action, MemberAction::SetNick) {
            return None;
        }
        Some(MemberRequest {
            team: team.team_id.clone(),
            kind: team.team_type,
            value: value.into(),
            action,
        })
    }
    pub fn resolve(&mut self, application: Application, accept: bool, me: &str) {
        match application {
            Application::Friend(mut request) => {
                if !self.current_friend_delivery(&request) {
                    return;
                }
                request.status = if accept {
                    nim::FriendAddApplicationStatus::Agreed
                } else {
                    nim::FriendAddApplicationStatus::Rejected
                };
                self.record_friend_request(request, me);
            }
            Application::Team(mut request) => {
                if !self.current_team_delivery(&request) {
                    return;
                }
                request.action_status = if accept {
                    nim::TeamJoinActionStatus::Agreed
                } else {
                    nim::TeamJoinActionStatus::Rejected
                };
                self.record_team_request(request);
            }
        }
    }
    pub async fn save_alias(account: &str, alias: &str) -> nim::Result<()> {
        Client::friend_service()?
            .set_friend_info(
                account,
                &nim::FriendSetParams {
                    alias: Some(alias.into()),
                    ..Default::default()
                },
            )
            .await
    }
    pub async fn delete_friend(account: &str) -> nim::Result<()> {
        Client::friend_service()?
            .delete_friend(account, &Default::default())
            .await
    }
    pub async fn save_team(
        team: Team,
        name: String,
        intro: String,
        announcement: String,
        avatar: Option<String>,
    ) -> nim::Result<Team> {
        let service = Client::team_service()?;
        let params = nim::UpdateTeamInfoParams {
            avatar: avatar.filter(|url| Some(url) != team.avatar.as_ref()),
            name: (!name.is_empty() && name != team.name).then_some(name),
            intro: (intro != team.intro.as_deref().unwrap_or_default()).then_some(intro),
            announcement: (announcement != team.announcement.as_deref().unwrap_or_default())
                .then_some(announcement),
            ..Default::default()
        };
        service
            .update_team_info(&team.team_id, team.team_type, &params, &Default::default())
            .await?;
        service.get_team_info(&team.team_id, team.team_type).await
    }
    pub async fn leave_team(id: &str, kind: TeamType) -> nim::Result<()> {
        Client::team_service()?.leave_team(id, kind).await
    }
    pub async fn join_team(id: String) -> nim::Result<Team> {
        Client::team_service()?
            .apply_join_team(&id, TeamType::Normal, "来自 Rune UIKit 的入群申请")
            .await
    }
    pub async fn search_teams(keyword: String) -> nim::Result<Vec<Team>> {
        Client::team_service()?
            .search_team_by_keyword(&keyword)
            .await
    }
}

#[derive(Default)]
pub struct ContactLookup {
    revision: u64,
    busy: bool,
    result: Option<ContactRow>,
    error: String,
}

impl ContactLookup {
    pub fn busy(&self) -> bool {
        self.busy
    }
    pub fn result(&self) -> Option<&ContactRow> {
        self.result.as_ref()
    }
    pub fn error(&self) -> &str {
        &self.error
    }
    pub fn clear(&mut self) {
        self.revision += 1;
        self.result = None;
        self.error.clear();
        self.busy = false;
    }
    pub fn search(&mut self, account: &str, me: &str) -> Option<u64> {
        if self.busy || account.is_empty() {
            return None;
        }
        self.clear();
        if account.eq_ignore_ascii_case(me) {
            self.error = "不能添加自己为好友".into();
            return None;
        }
        self.busy = true;
        Some(self.revision)
    }
    pub fn begin_application(&mut self) -> Option<u64> {
        if self.busy || self.result.is_none() {
            return None;
        }
        self.busy = true;
        self.revision += 1;
        Some(self.revision)
    }
    pub fn finish(&mut self, revision: u64) -> bool {
        if revision != self.revision {
            return false;
        }
        self.busy = false;
        true
    }
    pub async fn find_team(id: &str) -> nim::Result<Team> {
        Client::team_service()?
            .get_team_info_from_cloud(id, TeamType::Normal)
            .await
    }
    pub fn found_team(&mut self, revision: u64, id: &str, result: nim::Result<Team>) {
        if !self.finish(revision) {
            return;
        }
        match result {
            // is_valid_team includes the current user's membership. Cloud lookup
            // must also show effective teams which the user has not joined.
            Ok(team)
                if team.team_id == id
                    && team.team_type == TeamType::Normal
                    && team.is_team_effective =>
            {
                let row = ContactRow::from_team(&team);
                if row.team.as_ref().is_some_and(|t| t.is_discussion) {
                    self.error = "暂无搜索结果".into();
                } else {
                    self.result = Some(row);
                }
            }
            Ok(_) => self.error = "暂无搜索结果".into(),
            Err(e)
                if [
                    nim::ErrorCode::TeamNotExist,
                    nim::ErrorCode::InvalidParameter,
                    nim::ErrorCode::ParameterError,
                ]
                .iter()
                .any(|code| *code as u32 == e.code) =>
            {
                self.error = "暂无搜索结果".into()
            }
            Err(_) => self.error = "查找失败".into(),
        }
    }
    pub fn accept_user(
        &mut self,
        directory: &ContactStore,
        revision: u64,
        result: nim::Result<Option<nim::User>>,
    ) {
        if !self.finish(revision) {
            return;
        }
        match result {
            Ok(Some(user)) => {
                let title = directory
                    .friend(&user.account_id)
                    .map(|c| c.title.clone())
                    .or(user.name.filter(|n| !n.is_empty()))
                    .unwrap_or_else(|| user.account_id.clone());
                self.result = Some(ContactRow {
                    id: user.account_id,
                    title,
                    avatar: user.avatar,
                    ..Default::default()
                });
            }
            Ok(None) => self.error = "查无此账号".into(),
            Err(e) => self.error = format!("搜索失败：{e}"),
        }
    }
}

#[cfg(test)]
mod application_tests {
    use super::*;
    #[test]
    fn verification_order_terminal_state_and_greeting_scope() {
        let mut dir = ContactStore::default();
        for (id, time) in [("aaa", 1), ("zzz", 2), ("zzz", 2)] {
            dir.record_friend_request(
                FriendAddApplication {
                    applicant_account_id: id.into(),
                    recipient_account_id: "me".into(),
                    timestamp: time,
                    ..Default::default()
                },
                "me",
            );
        }
        assert_eq!(dir.pending_count("me"), 2);
        assert_eq!(dir.rows()[0].title, "zzz");
        dir.select(Some(dir.rows()[0].id.clone()));
        let app = Application::Friend(dir.friend_request("me").unwrap());
        assert_eq!(app.greeting_target("me").as_deref(), Some("me|1|zzz"));
        assert!(app.greeting_target("zzz").is_none());
        let stale = crate::sdk::ContactsSnapshot {
            rows: dir.rows().to_vec(),
            friend_requests: dir.friend_requests().to_vec(),
            team_requests: vec![],
            warning: None,
            unavailable: vec![],
        };
        let rev = dir.begin_refresh();
        dir.resolve(app, true, "me");
        assert!(dir.apply_snapshot(rev, stale));
        assert_eq!(dir.pending_count("me"), 1);
        assert!(dir.friend_request("me").is_none());
        assert_eq!(dir.rows()[0].request_status, Some("已同意"));
        let mut action = TeamJoinActionInfo {
            team_id: "123".into(),
            operator_account_id: "alice".into(),
            timestamp: 3,
            ..Default::default()
        };
        dir.record_team_request(action.clone());
        dir.select(Some(
            dir.filtered(ContactSection::Requests, "")[0].id.clone(),
        ));
        assert!(dir.team_request("me").is_some());
        action.action_status = nim::TeamJoinActionStatus::Rejected;
        dir.record_team_request(action);
        assert!(dir.team_request("me").is_none());
        assert_eq!(
            dir.filtered(ContactSection::Requests, "")[0].request_status,
            Some("已拒绝")
        );
    }
}

#[cfg(test)]
mod team_search_tests {
    use super::*;
    #[test]
    fn cloud_lookup_separates_membership_from_effective_teams() {
        let mut lookup = ContactLookup::default();
        for (team, visible) in [
            (
                Team {
                    team_id: "g".into(),
                    is_valid_team: false,
                    ..Default::default()
                },
                true,
            ),
            (
                Team {
                    team_id: "g".into(),
                    is_valid_team: true,
                    ..Default::default()
                },
                true,
            ),
            (
                Team {
                    team_id: "g".into(),
                    is_valid_team: false,
                    join_mode: nim::TeamJoinMode::Private,
                    ..Default::default()
                },
                true,
            ),
            (
                Team {
                    team_id: "g".into(),
                    is_team_effective: false,
                    ..Default::default()
                },
                false,
            ),
            (
                Team {
                    team_id: "g".into(),
                    is_discussion: true,
                    ..Default::default()
                },
                false,
            ),
            (
                Team {
                    team_id: "g".into(),
                    server_extension: Some(r#"{"im_ui_kit_group":true}"#.into()),
                    ..Default::default()
                },
                false,
            ),
            (
                Team {
                    team_id: "other".into(),
                    ..Default::default()
                },
                false,
            ),
        ] {
            let ticket = lookup.search("g", "").unwrap();
            lookup.found_team(ticket, "g", Ok(team));
            assert_eq!(lookup.result().is_some(), visible);
            assert_eq!(lookup.error().is_empty(), visible);
        }
    }
}
