//! Format the structured fields of historical and live team notifications.
//! Resolve names and manager labels at display time, like normal chat rows.
use super::*;
use nim::{MessageNotificationType::*, UpdatedTeamInfo};

fn changes(info: &UpdatedTeamInfo, managers: bool) -> Option<String> {
    let en = ui::i18n::english();
    let scope = |all: bool| {
        if all {
            t("全体成员")
        } else if managers {
            t("群主和管理员")
        } else {
            t("群主")
        }
    };
    let mut parts = Vec::new();
    if info.avatar.is_some() {
        parts.push(tr_format!("更新了群头像", "updated the team avatar"));
    }
    if let Some(name) = &info.name {
        parts.push(tr_format!(
            "更新群名称为“{name}”",
            "renamed the team to “{name}”"
        ));
    }
    if info.intro.is_some() {
        parts.push(tr_format!("更新了群介绍", "updated the team introduction"));
    }
    if info.announcement.is_some() {
        parts.push(tr_format!("更新了群公告", "updated the team announcement"));
    }
    if let Some(mode) = info.invite_mode {
        let role = scope(mode == nim::TeamInviteMode::All);
        parts.push(tr_format!(
            "更新了群权限“邀请他人权限”为“{role}”",
            "changed who can invite to “{role}”"
        ));
    }
    if let Some(mode) = info.update_info_mode {
        let role = scope(mode == nim::TeamUpdateInfoMode::All);
        parts.push(tr_format!(
            "更新了群权限“群资料修改权限”为“{role}”",
            "changed who can edit the team to “{role}”"
        ));
    }
    if let Some(mode) = info.chat_banned_mode {
        parts.push(if mode == nim::TeamChatBannedMode::None {
            tr_format!("更新了\"群禁言\"为 关闭", "turned off team mute")
        } else {
            tr_format!("更新了\"群禁言\"为 开启", "turned on team mute")
        });
    }
    match info.join_mode {
        Some(nim::TeamJoinMode::Apply) => parts.push(tr_format!(
            "开启了入群审核",
            "enabled approval for join requests"
        )),
        Some(nim::TeamJoinMode::Free) => parts.push(tr_format!(
            "关闭了入群审核",
            "disabled approval for join requests"
        )),
        Some(nim::TeamJoinMode::Private) => parts.push(tr_format!(
            "设置为仅限邀请入群",
            "made the team invite-only"
        )),
        _ => {}
    }
    match info.agree_mode {
        Some(nim::TeamAgreeMode::Auth) => parts.push(tr_format!(
            "开启了入群邀请需要同意",
            "enabled invitation confirmation"
        )),
        Some(nim::TeamAgreeMode::NoAuth) => parts.push(tr_format!(
            "关闭了入群邀请需要同意",
            "disabled invitation confirmation"
        )),
        _ => {}
    }
    if let Some(ext) = info
        .server_extension
        .as_deref()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
    {
        for key in ["yxAllowAt", "yxAllowTop"] {
            if ext["lastOpt"].as_str().is_some_and(|op| op != key) {
                continue;
            }
            if let Some(value @ ("all" | "manager")) = ext[key].as_str() {
                let role = scope(value == "all");
                parts.push(if key == "yxAllowAt" {
                    tr_format!(
                        "更新了\"@所有人权限\"为“{role}”",
                        "changed who can mention everyone to “{role}”"
                    )
                } else {
                    tr_format!(
                        "更新了\"置顶消息权限\"为“{role}”",
                        "changed who can pin messages to “{role}”"
                    )
                });
            }
        }
    }
    (!parts.is_empty()).then(|| parts.join(if en { ", " } else { "、" }))
}

impl ImKitApp {
    pub(crate) fn team_notice(&self, m: &model::ChatMessage) -> Option<String> {
        let Some(nim::MessageAttachment::TeamNotification(note)) = &m.source.attachment else {
            return None;
        };
        let sender = self.store.message_sender(m);
        let names = || {
            note.target_ids
                .iter()
                .filter(|id| !id.is_empty())
                .map(|id| {
                    self.store
                        .messages
                        .roster()
                        .iter()
                        .find(|member| member.account_id == *id)
                        .map(|member| self.store.member_label(member))
                        .or_else(|| self.store.directory.friend(id).map(|f| f.title.clone()))
                        .or_else(|| {
                            self.store
                                .directory
                                .profile(id)
                                .and_then(|u| u.name.clone())
                        })
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| id.clone())
                })
                .collect::<Vec<_>>()
                .join(if ui::i18n::english() { ", " } else { "、" })
        };
        let (who, what) = match note.r#type {
            TeamUpdateTinfo | SuperTeamUpdateTinfo => (
                sender.clone(),
                changes(
                    note.updated_team_info.as_ref()?,
                    self.store.settings.preferences.team_managers,
                )?,
            ),
            TeamInvite | SuperTeamInvite => (names(), tr_format!("加入群组", "joined the team")),
            TeamApplyPass | SuperTeamApplyPass | TeamInviteAccept | SuperTeamInviteAccept => {
                (sender.clone(), tr_format!("加入群组", "joined the team"))
            }
            TeamLeave | SuperTeamLeave => {
                (sender.clone(), tr_format!("离开了群组", "left the team"))
            }
            TeamKick | SuperTeamKick => (
                names(),
                tr_format!("被移出群组", "was removed from the team"),
            ),
            TeamAddManager | SuperTeamAddManager => {
                (names(), tr_format!("被任命为管理员", "was made a manager"))
            }
            TeamRemoveManager | SuperTeamRemoveManager => (
                names(),
                tr_format!("被移除管理员", "is no longer a manager"),
            ),
            TeamOwnerTransfer | SuperTeamOwnerTransfer => {
                (names(), tr_format!("成为新群主", "became the new owner"))
            }
            TeamDismiss | SuperTeamDismiss => (
                sender.clone(),
                tr_format!("解散了群组", "disbanded the team"),
            ),
            _ => return None,
        };
        (!who.is_empty()).then(|| format!("{who} {what}"))
    }
}

#[test]
fn notifications_use_changed_fields_and_current_manager_preference() {
    let info = UpdatedTeamInfo {
        name: Some("设计 2".into()),
        join_mode: Some(nim::TeamJoinMode::Apply),
        agree_mode: Some(nim::TeamAgreeMode::NoAuth),
        invite_mode: Some(nim::TeamInviteMode::Manager),
        server_extension: Some(
            r#"{"yxAllowAt":"all","yxAllowTop":"manager","lastOpt":"yxAllowTop"}"#.into(),
        ),
        ..Default::default()
    };
    let text = changes(&info, true).unwrap();
    assert!(
        text.contains("设计 2")
            && text.contains("开启了入群审核")
            && text.contains("关闭了入群邀请需要同意")
    );
    assert!(
        text.contains("群主和管理员") && text.contains("置顶消息权限") && !text.contains("@所有人")
    );
    let text = changes(&info, false).unwrap();
    assert!(text.contains("群主") && !text.contains("管理员"));
    assert!(
        changes(
            &UpdatedTeamInfo {
                server_extension: Some("bad".into()),
                ..Default::default()
            },
            true
        )
        .is_none()
    );
}
