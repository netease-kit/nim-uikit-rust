//! Resolve destructive operations twice, when showing and when confirming the
//! dialog. A live membership change may invalidate either role or target.
use super::RootStore;
use nim::{
    Client, Team, TeamChatBannedMode, TeamInviteMode, TeamMemberRole, TeamType, TeamUpdateInfoMode,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TeamAction {
    Transfer(String),
    Dismiss,
    Kick(String),
    SetManager(String, bool),
    AllowEdit(bool),
    AllowInvite(bool),
    AllowMentionAll(bool),
    AllowTop(bool),
    RequireConsent(bool),
    RequireApproval(bool),
    BanNormal(bool),
}

#[derive(Clone, Copy, Default)]
pub struct TeamAccess {
    pub owner: bool,
    pub manager: bool,
    pub edit: bool,
    pub invite: bool,
}

pub struct TeamRequest {
    pub id: String,
    pub kind: TeamType,
    extension: Option<String>,
    action: TeamAction,
}

pub struct ManagerUpdate {
    team: String,
    kind: TeamType,
    demote: Vec<String>,
    promote: Vec<String>,
}

impl ManagerUpdate {
    // Demote first so replacing a manager works when the team is at the limit.
    // The SDK accepts one role per request. A partial change requires a refresh.
    pub async fn execute(self) -> Result<(), (bool, String)> {
        let service = Client::team_service().map_err(|e| (false, e.to_string()))?;
        let mut changed = false;
        for (accounts, role) in [
            (&self.demote, TeamMemberRole::Normal),
            (&self.promote, TeamMemberRole::Manager),
        ] {
            if !accounts.is_empty() {
                service
                    .update_team_member_role(&self.team, self.kind, accounts, role)
                    .await
                    .map_err(|e| (changed, e.to_string()))?;
                changed = true;
            }
        }
        Ok(())
    }
}

impl RootStore {
    pub fn manager_update(
        &self,
        id: &str,
        initial: &[String],
        selected: &[String],
    ) -> Option<ManagerUpdate> {
        use std::collections::HashSet;
        let team = self.directory.selected_team().filter(|t| t.team_id == id)?;
        let before: HashSet<_> = initial.iter().collect();
        let after: HashSet<_> = selected.iter().collect();
        if before == after || before.len() != initial.len() || after.len() != selected.len() {
            return None;
        }
        let current: HashSet<_> = self
            .directory
            .members()
            .iter()
            .filter(|m| m.team_id == id && m.member_role == Some(TeamMemberRole::Manager))
            .map(|m| &m.account_id)
            .collect();
        if before != current {
            return None;
        }
        let demote: Vec<_> = initial
            .iter()
            .filter(|id| !after.contains(id))
            .cloned()
            .collect();
        let promote: Vec<_> = selected
            .iter()
            .filter(|id| !before.contains(id))
            .cloned()
            .collect();
        for (accounts, on) in [(&demote, false), (&promote, true)] {
            for account in accounts {
                self.team_request(id, TeamAction::SetManager(account.clone(), on))?;
            }
        }
        Some(ManagerUpdate {
            team: id.into(),
            kind: team.team_type,
            demote,
            promote,
        })
    }

    pub fn can_invite_to(&self, team: &Team, id: &str) -> bool {
        self.team_access(team).invite
            && id != self.account()
            && self.directory.friend(id).is_some()
            && !self.directory.block_list().iter().any(|b| b == id)
            && !self.directory.members().iter().any(|m| m.account_id == id)
    }
    pub async fn invite_selected(team: Team, accounts: Vec<String>) -> Result<(), String> {
        let failed = Client::team_service()
            .map_err(|e| e.to_string())?
            .invite_member(
                &team.team_id,
                team.team_type,
                &accounts,
                "来自 Rune UIKit 的邀请",
            )
            .await
            .map_err(|e| e.to_string())?;
        if failed.is_empty() {
            Ok(())
        } else {
            Err(failed.join("、"))
        }
    }
    pub fn member_label(&self, m: &nim::TeamMember) -> String {
        let friend = self.directory.friend(&m.account_id);
        friend
            .map(|f| f.alias.as_str())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| m.team_nick.as_deref().filter(|s| !s.trim().is_empty()))
            .or_else(|| friend.map(|f| f.title.as_str()))
            .or_else(|| self.directory.profile(&m.account_id)?.name.as_deref())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&m.account_id)
            .to_owned()
    }

    pub fn team_access(&self, team: &Team) -> TeamAccess {
        if !team.is_valid_team || !team.is_team_effective || self.account().is_empty() {
            return TeamAccess::default();
        }
        let role = self
            .directory
            .members()
            .iter()
            .find(|m| m.team_id == team.team_id && m.account_id == self.account())
            .and_then(|m| m.member_role);
        let owner = team.owner_account_id == self.account()
            || (team.owner_account_id.is_empty() && role == Some(TeamMemberRole::Owner));
        let manager = owner || role == Some(TeamMemberRole::Manager);
        TeamAccess {
            owner,
            manager,
            edit: manager || team.update_info_mode == TeamUpdateInfoMode::All,
            invite: manager || team.invite_mode == TeamInviteMode::All,
        }
    }
    pub fn team_request(&self, id: &str, action: TeamAction) -> Option<TeamRequest> {
        let team = self.directory.selected_team().filter(|t| t.team_id == id)?;
        let access = self.team_access(team);
        let role = |user: &str| {
            self.directory
                .members()
                .iter()
                .find(|m| {
                    m.team_id == id
                        && m.account_id == user
                        && user != self.account()
                        && user != team.owner_account_id
                })
                .and_then(|m| m.member_role)
        };
        let mut extension = None;
        let valid = match &action {
            TeamAction::AllowMentionAll(on) | TeamAction::AllowTop(on) => {
                let key = if matches!(action, TeamAction::AllowTop(_)) {
                    "yxAllowTop"
                } else {
                    "yxAllowAt"
                };
                let mut data = match team.server_extension.as_deref().filter(|s| !s.is_empty()) {
                    None => serde_json::Map::new(),
                    Some(raw) => {
                        serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(raw)
                            .ok()?
                    }
                };
                data.insert(key.into(), if *on { "all" } else { "manager" }.into());
                data.insert("lastOpt".into(), key.into());
                extension = Some(serde_json::Value::Object(data).to_string());
                access.manager && !team.is_discussion
            }
            TeamAction::Dismiss => access.owner,
            TeamAction::Transfer(user) => {
                access.owner
                    && !team.is_discussion
                    && matches!(
                        role(user),
                        Some(TeamMemberRole::Normal | TeamMemberRole::Manager)
                    )
            }
            TeamAction::Kick(user) => {
                access.manager
                    && (role(user) == Some(TeamMemberRole::Normal)
                        || access.owner && role(user) == Some(TeamMemberRole::Manager))
            }
            TeamAction::SetManager(user, on) => {
                access.owner
                    && !team.is_discussion
                    && self.settings.preferences.team_managers
                    && role(user)
                        == Some(if *on {
                            TeamMemberRole::Normal
                        } else {
                            TeamMemberRole::Manager
                        })
            }
            TeamAction::RequireApproval(_) => {
                access.manager
                    && !team.is_discussion
                    && team.join_mode != nim::TeamJoinMode::Private
            }
            TeamAction::RequireConsent(_)
            | TeamAction::AllowEdit(_)
            | TeamAction::AllowInvite(_) => access.manager && !team.is_discussion,
            TeamAction::BanNormal(_) => {
                access.manager
                    && !team.is_discussion
                    && team.chat_banned_mode != TeamChatBannedMode::BannedAll
            }
        };
        valid.then(|| TeamRequest {
            id: id.to_owned(),
            kind: team.team_type,
            extension,
            action,
        })
    }
}

impl TeamRequest {
    pub async fn execute(&self) -> nim::Result<()> {
        let service = Client::team_service()?;
        let id = &self.id;
        let kind = self.kind;
        match &self.action {
            TeamAction::Transfer(target) => {
                service.transfer_team_owner(id, kind, target, false).await
            }
            TeamAction::Dismiss => service.dismiss_team(id, kind).await,
            TeamAction::Kick(target) => {
                service
                    .kick_member(id, kind, std::slice::from_ref(target))
                    .await
            }
            TeamAction::SetManager(target, on) => {
                service
                    .update_team_member_role(
                        id,
                        kind,
                        std::slice::from_ref(target),
                        if *on {
                            TeamMemberRole::Manager
                        } else {
                            TeamMemberRole::Normal
                        },
                    )
                    .await
            }
            TeamAction::BanNormal(on) => {
                service
                    .set_team_chat_banned_mode(
                        id,
                        kind,
                        if *on {
                            TeamChatBannedMode::BannedNormal
                        } else {
                            TeamChatBannedMode::None
                        },
                    )
                    .await
            }
            TeamAction::AllowEdit(on)
            | TeamAction::AllowInvite(on)
            | TeamAction::RequireConsent(on)
            | TeamAction::RequireApproval(on)
            | TeamAction::AllowTop(on)
            | TeamAction::AllowMentionAll(on) => {
                let mut params = nim::UpdateTeamInfoParams::default();
                if matches!(self.action, TeamAction::RequireConsent(_)) {
                    params.agree_mode = Some(if *on {
                        nim::TeamAgreeMode::Auth
                    } else {
                        nim::TeamAgreeMode::NoAuth
                    });
                } else if matches!(self.action, TeamAction::RequireApproval(_)) {
                    params.join_mode = Some(if *on {
                        nim::TeamJoinMode::Apply
                    } else {
                        nim::TeamJoinMode::Free
                    });
                } else if matches!(
                    self.action,
                    TeamAction::AllowMentionAll(_) | TeamAction::AllowTop(_)
                ) {
                    params.server_extension = self.extension.clone();
                } else if matches!(self.action, TeamAction::AllowEdit(_)) {
                    params.update_info_mode = Some(if *on {
                        TeamUpdateInfoMode::All
                    } else {
                        TeamUpdateInfoMode::Manager
                    });
                } else {
                    params.invite_mode = Some(if *on {
                        TeamInviteMode::All
                    } else {
                        TeamInviteMode::Manager
                    });
                }
                service
                    .update_team_info(id, kind, &params, &Default::default())
                    .await
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ContactRow;
    #[test]
    fn manager_batches_revalidate_roles_and_keep_join_order_within_roles() {
        use TeamMemberRole::{Manager, Normal, Owner};
        let mut root = RootStore::default();
        root.login(crate::sdk::LoginResult {
            account: "me".into(),
            ..Default::default()
        });
        root.settings.preferences.team_managers = true;
        let d = &mut root.directory;
        d.upsert(ContactRow::from_team(&Team {
            team_id: "g".into(),
            owner_account_id: "me".into(),
            ..Default::default()
        }));
        d.select(Some("g".into()));
        let version = d.begin_members();
        d.apply_members(
            "g",
            version,
            [
                ("d", Normal, 4),
                ("b", Manager, 5),
                ("me", Owner, 6),
                ("a", Manager, 2),
                ("c", Normal, 1),
            ]
            .into_iter()
            .map(|(id, role, time)| nim::TeamMember {
                account_id: id.into(),
                team_id: "g".into(),
                member_role: Some(role),
                join_time: Some(time),
                ..Default::default()
            })
            .collect(),
        );
        assert_eq!(
            d.members()
                .iter()
                .map(|m| m.account_id.as_str())
                .collect::<Vec<_>>(),
            ["me", "a", "b", "c", "d"]
        );
        let before = ["a".into(), "b".into()];
        let update = root
            .manager_update("g", &before, &["c".into(), "d".into()])
            .unwrap();
        assert_eq!(update.promote, ["c", "d"]);
        assert_eq!(update.demote, ["a", "b"]);
        assert!(root.manager_update("g", &before, &before).is_none());
        assert!(root.manager_update("g", &before, &["me".into()]).is_none());
        assert!(
            root.manager_update("g", &before, &["c".into(), "c".into()])
                .is_none()
        );
        assert!(root.manager_update("g", &["a".into()], &[]).is_none());
        assert!(
            root.manager_update("g", &before, &[])
                .unwrap()
                .promote
                .is_empty()
        );
        root.settings.preferences.team_managers = false;
        assert!(root.manager_update("g", &before, &[]).is_none());
    }
    #[test]
    fn manager_can_edit_permissions_but_cannot_promote_or_change_private_join_mode() {
        let mut state = RootStore::default();
        state.login(crate::sdk::LoginResult {
            account: "manager".into(),
            ..Default::default()
        });
        let team = Team {
            team_id: "g".into(),
            owner_account_id: "owner".into(),
            server_extension: Some(r#"{"yxAllowAt":"manager","preserve":"custom"}"#.into()),
            ..Default::default()
        };
        let d = &mut state.directory;
        d.upsert(ContactRow::from_team(&team));
        d.select(Some("g".into()));
        let rev = d.begin_members();
        d.apply_members(
            "g",
            rev,
            vec![
                nim::TeamMember {
                    team_id: "g".into(),
                    account_id: "manager".into(),
                    member_role: Some(TeamMemberRole::Manager),
                    ..Default::default()
                },
                nim::TeamMember {
                    team_id: "g".into(),
                    account_id: "other".into(),
                    member_role: Some(TeamMemberRole::Normal),
                    ..Default::default()
                },
            ],
        );
        for on in [true, false] {
            assert!(
                state
                    .team_request("g", TeamAction::RequireApproval(on))
                    .is_some()
            );
            assert!(
                state
                    .team_request("g", TeamAction::RequireConsent(on))
                    .is_some()
            );
            let req = state.team_request("g", TeamAction::AllowTop(on)).unwrap();
            let ext: serde_json::Value =
                serde_json::from_str(req.extension.as_deref().unwrap()).unwrap();
            assert_eq!(ext["preserve"], "custom");
            assert_eq!(ext["yxAllowAt"], "manager");
            assert_eq!(ext["yxAllowTop"], if on { "all" } else { "manager" });
        }
        assert!(
            state
                .team_request("g", TeamAction::SetManager("other".into(), true))
                .is_none()
        );
        assert!(
            state
                .team_request("g", TeamAction::Transfer("other".into()))
                .is_none()
        );
        state.directory.upsert(ContactRow::from_team(&Team {
            join_mode: nim::TeamJoinMode::Private,
            ..team
        }));
        assert!(
            state
                .team_request("g", TeamAction::RequireApproval(false))
                .is_none()
        );
    }
}
