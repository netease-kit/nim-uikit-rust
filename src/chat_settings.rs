//! Conversation settings stay inside the current GPUI window.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sheet {
    Main,
    Info,
    Members,
    Management,
    Transfer,
    Invite,
    Managers,
}

fn card() -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .p(px(12.))
        .gap(px(10.))
        .rounded(px(8.))
        .bg(rgb(PANEL))
}
fn row() -> gpui::Div {
    div().flex().items_center().gap(px(12.)).min_h(px(32.))
}
impl ImKitApp {
    pub(super) fn open_settings_drawer(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.store.messages.selected() != Some(id) {
            return;
        }
        let Some((kind, peer)) = parse_conversation_id(id) else {
            return;
        };
        self.chat_popup = None;
        self.hovered_message = None;
        self.team_permission = None;
        self.chat_settings = Some(Sheet::Main);
        self.stop_playback();
        if kind != nim::ConversationType::P2P {
            self.select_contact(peer.to_owned(), cx);
        }
        cx.notify();
    }
    pub(super) fn back_from_settings(&mut self, cx: &mut Context<Self>) {
        if self.team_permission.take().is_some() {
            cx.notify();
            return;
        }
        self.chat_settings = match self.chat_settings {
            Some(Sheet::Main) | None => None,
            Some(Sheet::Managers) => Some(Sheet::Management),
            _ => Some(Sheet::Main),
        };
        cx.notify();
    }
    fn my_nick(&self) -> Option<&str> {
        self.store
            .directory
            .members()
            .iter()
            .find(|m| m.account_id == self.store.account())
            .map(|m| m.team_nick.as_deref().unwrap_or_default())
    }
    pub(super) fn accept_members(
        &mut self,
        id: &str,
        revision: u64,
        members: Vec<nim::TeamMember>,
        cx: &mut Context<Self>,
    ) {
        if !self.store.directory.accepts_members(id, revision) {
            return;
        }
        let untouched = self.team_nick == self.my_nick().unwrap_or_default();
        if let Some(chat) = self.store.messages.selected().map(str::to_owned)
            && self.store.chat_team().is_some_and(|t| t.team_id == id)
        {
            let version = self.store.messages.begin_roster();
            self.store
                .messages
                .set_roster(&chat, version, members.clone());
        }
        self.store.directory.apply_members(id, revision, members);
        if let Some(team) = self.store.directory.selected_team() {
            let access = self.store.team_access(team);
            let revoked = match self.chat_settings {
                Some(Sheet::Management) => !access.manager,
                Some(Sheet::Managers | Sheet::Transfer) => !access.owner,
                Some(Sheet::Invite) => !access.invite,
                _ => false,
            };
            if revoked {
                self.team_permission = None;
                self.team_selection.clear();
                self.initial_managers.clear();
                self.chat_settings = Some(Sheet::Main);
            }
        }
        if untouched {
            self.set_text_input_value(
                "team-nick",
                self.my_nick().unwrap_or_default().to_owned(),
                cx,
            );
        }
    }
    pub(super) fn save_team_nick(&mut self, cx: &mut Context<Self>) {
        if self.chat_settings == Some(Sheet::Main)
            && self
                .store
                .directory
                .selected_team()
                .is_some_and(|team| !team.is_discussion)
            && self.my_nick().is_some_and(|s| s != self.team_nick.trim())
        {
            self.change_member(MemberAction::SetNick, cx);
        }
    }
    pub(super) fn confirm_team_action(&mut self, action: TeamAction, cx: &mut Context<Self>) {
        let Some(id) = self.store.directory.selected().map(str::to_owned) else {
            return;
        };
        if !self.team_busy && self.store.team_request(&id, action.clone()).is_some() {
            self.request_confirm(ConfirmAction::ChangeTeam(id, action), cx);
        }
    }
    pub(super) fn execute_team_action(
        &mut self,
        id: String,
        action: TeamAction,
        cx: &mut Context<Self>,
    ) {
        if self.team_busy {
            return;
        }
        let Some(request) = self.store.team_request(&id, action.clone()) else {
            self.show_toast(ToastKind::Info, t("群成员或权限已变更，请重新选择"), cx);
            return;
        };
        let kind = request.kind;
        self.team_busy = true;
        self.run_request(
            cx,
            async move { request.execute().await },
            move |app, result, cx| {
                app.team_busy = false;
                if let Err(e) = result {
                    app.show_toast(
                        ToastKind::Error,
                        tr_format!("群操作失败：{e}", "Team operation failed: {e}"),
                        cx,
                    );
                    return;
                }
                if action == TeamAction::Dismiss {
                    let removal = app.store.remove_team(&id, kind);
                    app.finish_team_removal(removal, cx);
                } else if app.store.directory.selected() == Some(&id) {
                    if matches!(action, TeamAction::Transfer(_)) && app.chat_settings.is_some() {
                        app.chat_settings = Some(Sheet::Main);
                    }
                    app.load_team_members(id, cx);
                }
                app.load_contacts_after_login(cx);
                app.show_toast(
                    ToastKind::Success,
                    match action {
                        TeamAction::Transfer(_) => t("已转让群主"),
                        TeamAction::Dismiss => t("已解散群聊"),
                        TeamAction::Kick(_) => t("已移出成员"),
                        _ => t("群设置已更新"),
                    },
                    cx,
                );
            },
        );
        cx.notify();
    }
    fn settings_link(
        &self,
        id: &'static str,
        label: String,
        sheet: Sheet,
        cx: &Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        row()
            .id(id)
            .action(id, label.clone(), true)
            .cursor_pointer()
            .hover(|v| v.bg(rgb(0xf6f8fa)))
            .child(div().flex_1().truncate().child(label))
            .child(electron_img("icon-jiantou.png").size(px(14.)))
            .on_click(cx.listener(move |app, _, _, cx| {
                if matches!(
                    sheet,
                    Sheet::Members | Sheet::Transfer | Sheet::Managers | Sheet::Invite
                ) {
                    app.team_selection.clear();
                    if sheet == Sheet::Managers {
                        app.team_selection = app
                            .store
                            .directory
                            .members()
                            .iter()
                            .filter(|m| m.member_role == Some(TeamMemberRole::Manager))
                            .map(|m| m.account_id.clone())
                            .collect();
                        app.initial_managers = app.team_selection.clone();
                    }
                    app.set_text_input_value("team-member-account", "", cx);
                }
                app.team_permission = None;
                app.chat_settings = Some(sheet);
                cx.notify();
            }))
    }
    fn direct_settings(&self, peer: String, cx: &Context<Self>) -> AnyElement {
        let name = self
            .store
            .directory
            .friend(&peer)
            .map_or(peer.clone(), |c| c.title.clone());
        div()
            .bg(rgb(PANEL))
            .size_full()
            .child(
                row()
                    .p(px(20.))
                    .pb(px(10.))
                    .gap(px(16.))
                    .id("settings-peer")
                    .action("settings-peer", t("查看名片"), true)
                    .cursor_pointer()
                    .on_click(cx.listener({
                        let peer = peer.clone();
                        move |app, _, _, cx| app.open_card(peer.clone(), cx)
                    }))
                    .child(self.user_avatar(&peer, &name, 36.))
                    .child(name),
            )
            .child(
                row()
                    .id("chat-add-member")
                    .action("chat-add-member", t("添加聊天成员"), true)
                    .mx(px(10.))
                    .px(px(10.))
                    .py(px(16.))
                    .cursor_pointer()
                    .hover(|v| v.bg(rgb(0xf8f9fa)))
                    .child(electron_img("icon-tianjiaanniu.png").size(px(20.)))
                    .child(t("添加聊天成员"))
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.chat_settings = None;
                        app.open_create_team_modal(cx);
                        if app.can_invite_friend(&peer) {
                            app.create_team_selected.push(peer.clone());
                        }
                        cx.notify();
                    })),
            )
            .into_any_element()
    }
    pub(super) fn settings_drawer(&self, sheet: Sheet, cx: &Context<Self>) -> AnyElement {
        let Some((kind, peer)) = self
            .store
            .messages
            .selected()
            .and_then(parse_conversation_id)
        else {
            return div().into_any_element();
        };
        let title = match sheet {
            Sheet::Main => t("设置"),
            Sheet::Info => t("群资料"),
            Sheet::Members if self.store.chat_team().is_some_and(|t| t.is_discussion) => {
                t("讨论组成员")
            }
            Sheet::Members => t("群成员"),
            Sheet::Management => t("群管理"),
            Sheet::Transfer => t("群成员"),
            Sheet::Managers => t("管理管理员"),
            Sheet::Invite => t("添加群成员"),
        };
        let body = if kind == nim::ConversationType::P2P {
            self.direct_settings(peer.into(), cx)
        } else if let Some(team) = self
            .store
            .directory
            .selected_team()
            .filter(|t| t.team_id == peer)
        {
            self.team_settings(team, sheet, cx)
        } else {
            div().p(px(20.)).child(t("暂无群资料")).into_any_element()
        };
        div()
            .id("settings-drawer-mask")
            .absolute()
            .inset_0()
            .occlude()
            .on_click(cx.listener(|app, _, _, cx| {
                app.chat_settings = None;
                cx.notify();
            }))
            .child(
                div()
                    .id("settings-drawer")
                    .action("settings-drawer", title, true)
                    .absolute()
                    .top(px(96.))
                    .right(px(52.))
                    .bottom_0()
                    .w(px(
                        if matches!(sheet, Sheet::Invite | Sheet::Managers | Sheet::Transfer) {
                            580.
                        } else {
                            360.
                        },
                    ))
                    .max_w(gpui::relative(0.9))
                    .text_size(px(14.))
                    .line_height(px(22.))
                    .text_color(rgb(0x333333))
                    .bg(rgb(PANEL))
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
                    .child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .justify_between()
                            .px(px(10.))
                            .py(px(16.))
                            .border_b_1()
                            .border_color(rgb(0xf0f0f0))
                            .child(
                                div()
                                    .id("settings-drawer-title")
                                    .ml(px(5.))
                                    .text_size(px(16.))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .when(sheet != Sheet::Main, |v| {
                                        v.cursor_pointer()
                                            .action("settings-back", t("返回"), true)
                                            .child("‹  ")
                                            .on_click(cx.listener(|app, _, _, cx| {
                                                app.back_from_settings(cx)
                                            }))
                                    })
                                    .child(title),
                            )
                            .child(
                                ui::components::icon_button_image(
                                    "settings-drawer-close",
                                    electron_image_source("icon-guanbi.png"),
                                    16.,
                                    false,
                                )
                                .action("settings-drawer-close", t("关闭"), true)
                                .on_click(cx.listener(
                                    |app, _, _, cx| {
                                        app.chat_settings = None;
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .id(("sheet-content", sheet as usize))
                            .flex_1()
                            .min_h(px(0.))
                            .overflow_y_scroll()
                            .bg(rgb(0xf5f6f7))
                            .child(body),
                    ),
            )
            .into_any_element()
    }
    fn team_settings(&self, team: &nim::Team, sheet: Sheet, cx: &Context<Self>) -> AnyElement {
        let access = self.store.team_access(team);
        let body = div().p(px(12.)).flex().flex_col().gap(px(12.));
        let members = self.store.directory.members();
        let id = team.team_id.clone();
        let member_name = |m: &nim::TeamMember| self.store.member_label(m);
        if sheet == Sheet::Info {
            return body
                .child(
                    card()
                        .child(tr_format!("群 ID　{id}", "Team ID  {id}"))
                        .when(access.edit, |v| {
                            v.child(t("群头像"))
                                .child(row().gap(px(6.)).children(
                                    contacts::TEAM_AVATARS.iter().enumerate().map(|(i, url)| {
                                        let checked = self
                                            .team_avatar
                                            .as_ref()
                                            .or(team.avatar.as_ref())
                                            .is_some_and(|a| a == url);
                                        div()
                                            .id(("team-avatar", i))
                                            .action(format!("team-avatar-{i}"), t("群头像"), true)
                                            .cursor_pointer()
                                            .border_2()
                                            .border_color(if checked {
                                                rgb(0x337eff)
                                            } else {
                                                rgba(0)
                                            })
                                            .rounded_full()
                                            .child(avatar("", "", Some(url), 36.))
                                            .on_click(cx.listener(move |app, _, _, cx| {
                                                app.team_avatar =
                                                    Some(contacts::TEAM_AVATARS[i].to_owned());
                                                cx.notify();
                                            }))
                                    }),
                                ))
                                .child(t("群名称"))
                                .child(self.dialog_input("team-name", cx))
                                .child(t("群简介"))
                                .child(self.dialog_input("team-intro", cx))
                                .child(t("群公告"))
                                .child(self.dialog_input("team-announcement", cx))
                                .child(self.button_with_enabled(
                                    "save-team-info",
                                    t("保存"),
                                    !self.team_busy,
                                    cx,
                                    Self::update_selected_team,
                                ))
                        })
                        .when(!access.edit, |v| {
                            v.child(team.name.clone())
                                .child(tr_format!(
                                    "群简介　{}",
                                    "Description  {}",
                                    team.intro.as_deref().unwrap_or(t("暂无"))
                                ))
                                .child(tr_format!(
                                    "群公告　{}",
                                    "Announcement  {}",
                                    team.announcement.as_deref().unwrap_or(t("暂无"))
                                ))
                        }),
                )
                .into_any_element();
        }
        if sheet != Sheet::Main {
            if matches!(sheet, Sheet::Invite | Sheet::Transfer | Sheet::Managers) {
                return self.member_picker(team, sheet, cx);
            }
            let manage = sheet == Sheet::Management;
            let mut panel = body;
            if manage && access.manager {
                let allow_top = !team
                    .server_extension
                    .as_deref()
                    .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
                    .is_some_and(|e| e["yxAllowTop"] == "manager");
                let mut controls = card();
                for (key, label, checked, action) in [
                    (
                        "team-allow-edit",
                        t("修改群资料权限"),
                        team.update_info_mode == nim::TeamUpdateInfoMode::All,
                        TeamAction::AllowEdit(
                            team.update_info_mode != nim::TeamUpdateInfoMode::All,
                        ),
                    ),
                    (
                        "team-allow-invite",
                        t("邀请成员权限"),
                        team.invite_mode == nim::TeamInviteMode::All,
                        TeamAction::AllowInvite(team.invite_mode != nim::TeamInviteMode::All),
                    ),
                    (
                        "team-allow-at",
                        t("@所有人权限"),
                        !self.store.group_restricts_all(),
                        TeamAction::AllowMentionAll(self.store.group_restricts_all()),
                    ),
                    (
                        "team-allow-top",
                        t("置顶消息权限"),
                        allow_top,
                        TeamAction::AllowTop(!allow_top),
                    ),
                    (
                        "team-consent",
                        t("邀请需同意"),
                        team.agree_mode == nim::TeamAgreeMode::Auth,
                        TeamAction::RequireConsent(team.agree_mode != nim::TeamAgreeMode::Auth),
                    ),
                    (
                        "team-approval",
                        t("入群审核"),
                        team.join_mode == nim::TeamJoinMode::Apply,
                        TeamAction::RequireApproval(team.join_mode != nim::TeamJoinMode::Apply),
                    ),
                    (
                        "team-ban-normal",
                        t("群禁言"),
                        team.chat_banned_mode != nim::TeamChatBannedMode::None,
                        TeamAction::BanNormal(
                            team.chat_banned_mode == nim::TeamChatBannedMode::None,
                        ),
                    ),
                ] {
                    let enabled =
                        !self.team_busy && self.store.team_request(&id, action.clone()).is_some();
                    let id = id.clone();
                    if key.starts_with("team-allow-") {
                        let open = self.team_permission == Some(key);
                        let role = if self.store.settings.preferences.team_managers {
                            t("群主和管理员")
                        } else {
                            t("群主")
                        };
                        let all = t("全体成员");
                        controls = controls.child(
                            row().child(div().flex_1().child(label)).child(
                                ui::components::dropdown_trigger(
                                    key,
                                    if checked { all } else { role },
                                    open,
                                    !enabled,
                                )
                                .action(key, label, enabled)
                                .when(enabled, |v| {
                                    v.on_click(cx.listener(move |app, _, _, cx| {
                                        app.team_permission = (!open).then_some(key);
                                        cx.notify();
                                    }))
                                }),
                            ),
                        );
                        if open && enabled {
                            for (choice, value) in [(role, false), (all, true)] {
                                let option = if value {
                                    "permission-all"
                                } else {
                                    "permission-manager"
                                };
                                let id = id.clone();
                                let action = action.clone();
                                controls = controls.child(
                                    ui::components::radio(option, choice, value == checked)
                                        .action(option, choice, true)
                                        .on_click(cx.listener(move |app, _, _, cx| {
                                            app.team_permission = None;
                                            if value != checked {
                                                app.execute_team_action(
                                                    id.clone(),
                                                    action.clone(),
                                                    cx,
                                                );
                                            }
                                            cx.notify();
                                        })),
                                );
                            }
                        }
                        continue;
                    }
                    controls = controls.child(
                        row().child(div().flex_1().child(label)).child(
                            ui::components::switch(key, checked, !enabled)
                                .action(key, label, enabled)
                                .when(enabled, |v| {
                                    v.on_click(cx.listener(move |app, _, _, cx| {
                                        app.execute_team_action(id.clone(), action.clone(), cx)
                                    }))
                                }),
                        ),
                    );
                }
                panel = panel.child(controls);
                if !self.store.settings.preferences.team_managers {
                    return panel.into_any_element();
                }
            }
            if manage {
                if !access.manager {
                    return panel.into_any_element();
                }
                if access.owner {
                    panel = panel.child(card().child(self.settings_link(
                        "edit-managers",
                        t("编辑管理员").into(),
                        Sheet::Managers,
                        cx,
                    )));
                }
            } else {
                panel = panel.child(card().child(self.member_search(cx)).when(
                    access.invite,
                    |v| {
                        v.child(self.settings_link(
                            "settings-invite",
                            t("添加群成员").into(),
                            Sheet::Invite,
                            cx,
                        ))
                    },
                ));
            }
            let query = if manage {
                String::new()
            } else {
                self.team_member_account.trim().to_lowercase()
            };
            let list = card().when(manage, |v| v.child(t("管理管理员"))).children(
                members.iter().enumerate().filter_map(|(i, m)| {
                    let user = m.account_id.clone();
                    let name = member_name(m);
                    if !name.to_lowercase().contains(&query)
                        && !user.to_lowercase().contains(&query)
                    {
                        return None;
                    }
                    let manager = m.member_role == Some(TeamMemberRole::Manager);
                    if manage && !manager {
                        return None;
                    }
                    let (label, action) = if manage {
                        (
                            if manager {
                                t("取消管理员")
                            } else {
                                t("设为管理员")
                            },
                            TeamAction::SetManager(user.clone(), !manager),
                        )
                    } else {
                        (t("移出"), TeamAction::Kick(user.clone()))
                    };
                    let enabled = self.store.team_request(&id, action.clone()).is_some();
                    let role = if user == team.owner_account_id {
                        t("群主")
                    } else if manager {
                        t("管理员")
                    } else {
                        ""
                    };
                    Some(
                        row()
                            .gap(px(8.))
                            .child(
                                div()
                                    .id(("member-card", i))
                                    .action(
                                        format!("member-card-{i}"),
                                        name.clone(),
                                        user != self.store.account(),
                                    )
                                    .cursor_pointer()
                                    .child(self.user_avatar(&user, &name, 36.))
                                    .on_click(cx.listener({
                                        let id = user.clone();
                                        move |app, _, _, cx| app.open_card(id.clone(), cx)
                                    })),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .child(div().truncate().child(name))
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(rgb(SUBTEXT))
                                            .truncate()
                                            .child(format!("{user}  {role}")),
                                    ),
                            )
                            .when(enabled && !self.team_busy, |v| {
                                v.child(
                                    ui::components::inline_action(
                                        ("member-action", i),
                                        label,
                                        true,
                                        !manage,
                                    )
                                    .action(format!("member-action-{i}"), label, true)
                                    .on_click(cx.listener(
                                        move |app, _, _, cx| {
                                            app.confirm_team_action(action.clone(), cx)
                                        },
                                    )),
                                )
                            }),
                    )
                }),
            );
            return panel
                .child(
                    list.when(
                        !query.is_empty()
                            && !members
                                .iter()
                                .any(|m| member_name(m).to_lowercase().contains(&query)),
                        |v| v.child(t("暂无搜索结果")),
                    ),
                )
                .into_any_element();
        }
        let conversation = self
            .store
            .messages
            .selected()
            .and_then(|cid| self.store.conversations.get(cid));
        let exit = if team.is_discussion {
            t("退出讨论组")
        } else if access.owner {
            t("解散群聊")
        } else {
            t("退出群聊")
        };
        let mut switches = card();
        if let Some(chat) = conversation {
            for (key, label, checked) in [
                ("settings-pin", t("置顶"), chat.pinned),
                (
                    "settings-mute",
                    if team.is_discussion {
                        t("讨论组免打扰")
                    } else {
                        t("群免打扰")
                    },
                    chat.muted,
                ),
            ] {
                if team.is_discussion && key == "settings-pin" {
                    continue;
                }
                let cid = chat.id.clone();
                switches = switches.child(
                    row().child(div().flex_1().child(label)).child(
                        ui::components::switch(key, checked, false)
                            .action(key, label, true)
                            .on_click(cx.listener(move |app, _, _, cx| {
                                if key == "settings-pin" {
                                    app.toggle_conversation_pin(cid.clone(), cx);
                                } else {
                                    app.toggle_conversation_mute(cid.clone(), cx);
                                }
                            })),
                    ),
                );
            }
        }
        body.child(
            card().child(
                row()
                    .child(avatar(&id, &team.name, team.avatar.as_deref(), 36.))
                    .child(
                        self.settings_link("team-info", team.name.clone(), Sheet::Info, cx)
                            .flex_1(),
                    ),
            ),
        )
        .child(
            card()
                .child(self.settings_link(
                    "team-members-page",
                    tr_format!(
                        "{}成员（{}）",
                        "{} members ({})",
                        if team.is_discussion {
                            t("讨论组")
                        } else {
                            t("群")
                        },
                        team.member_count
                    ),
                    Sheet::Members,
                    cx,
                ))
                .child(
                    row()
                        .flex_wrap()
                        .gap(px(10.))
                        .when(access.invite, |v| {
                            v.child(
                                div()
                                    .id("add-chat-member")
                                    .action("add-chat-member", t("邀请成员"), true)
                                    .size(px(36.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .bg(rgb(0xf1f5f8))
                                    .cursor_pointer()
                                    .child(electron_img("icon-tianjiaanniu.png").size(px(18.)))
                                    .on_click(cx.listener(|app, _, _, cx| {
                                        app.team_selection.clear();
                                        app.chat_settings = Some(Sheet::Invite);
                                        app.set_text_input_value("team-member-account", "", cx);
                                        cx.notify();
                                    })),
                            )
                        })
                        .children(members.iter().take(10).enumerate().map(|(i, m)| {
                            let id = m.account_id.clone();
                            div()
                                .id(("settings-member", i))
                                .action(
                                    format!("settings-member-{i}"),
                                    member_name(m),
                                    id != self.store.account(),
                                )
                                .child(self.user_avatar(&id, &member_name(m), 36.))
                                .cursor_pointer()
                                .on_click(
                                    cx.listener(move |app, _, _, cx| app.open_card(id.clone(), cx)),
                                )
                        })),
                ),
        )
        .when(!team.is_discussion, |v| {
            v.child(
                card()
                    .child(row().child(div().flex_1().child(t("我在群里的昵称"))).when(
                        self.my_nick().is_some_and(|n| n != self.team_nick.trim())
                            && !self.team_busy,
                        |v| {
                            v.child(
                                ui::components::inline_action("save-nick", t("保存"), true, false)
                                    .action("save-nick", t("保存"), true)
                                    .on_click(cx.listener(|app, _, _, cx| app.save_team_nick(cx))),
                            )
                        },
                    ))
                    .child(self.dialog_input("team-nick", cx)),
            )
        })
        .child(switches)
        .when(access.manager && !team.is_discussion, |v| {
            v.child(card().child(self.settings_link(
                "team-management",
                t("群管理").into(),
                Sheet::Management,
                cx,
            )))
        })
        .when(access.owner && !team.is_discussion, |v| {
            v.child(card().child(self.settings_link(
                "team-transfer",
                t("转让群主").into(),
                Sheet::Transfer,
                cx,
            )))
        })
        .child(
            card().child(
                div()
                    .id("team-exit")
                    .action("team-exit", exit, true)
                    .text_color(rgb(DANGER))
                    .text_center()
                    .cursor_pointer()
                    .child(exit)
                    .on_click(cx.listener(move |app, _, _, cx| {
                        if access.owner {
                            app.confirm_team_action(TeamAction::Dismiss, cx);
                        } else {
                            app.request_confirm(ConfirmAction::LeaveTeam(id.clone()), cx);
                        }
                    })),
            ),
        )
        .into_any_element()
    }
}

impl ImKitApp {
    fn member_search(&self, cx: &Context<Self>) -> gpui::Div {
        row()
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(self.dialog_input("team-member-account", cx)),
            )
            .when(!self.team_member_account.is_empty(), |v| {
                v.child(
                    ui::components::inline_action("clear-member-search", t("清空"), true, false)
                        .action("clear-member-search", t("清空"), true)
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.set_text_input_value("team-member-account", "", cx)
                        })),
                )
            })
    }

    fn toggle_picked_member(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.team_busy {
            return;
        }
        if self.team_selection.iter().any(|x| x == id) {
            self.team_selection.retain(|x| x != id);
        } else {
            if self.chat_settings == Some(Sheet::Transfer) {
                self.team_selection.clear();
            }
            self.team_selection.push(id.into());
        }
        cx.notify();
    }

    fn member_picker(&self, team: &nim::Team, sheet: Sheet, cx: &Context<Self>) -> AnyElement {
        let query = self.team_member_account.trim().to_lowercase();
        let transfer = sheet == Sheet::Transfer;
        let dir = &self.store.directory;
        let choices: Vec<_> = if sheet == Sheet::Invite {
            dir.rows()
                .iter()
                .enumerate()
                .filter(|(_, r)| r.kind == "好友" && self.store.can_invite_to(team, &r.id))
                .map(|(i, r)| (i, r.id.clone(), r.title.clone()))
                .collect()
        } else {
            dir.members()
                .iter()
                .enumerate()
                .filter(|(_, m)| {
                    !m.account_id.is_empty()
                        && m.account_id != self.store.account()
                        && m.account_id != team.owner_account_id
                        && matches!(
                            m.member_role,
                            Some(TeamMemberRole::Normal | TeamMemberRole::Manager)
                        )
                })
                .map(|(i, m)| (i, m.account_id.clone(), self.store.member_label(m)))
                .collect()
        };
        let selected = &self.team_selection;
        let n = selected.len();
        let enabled = !self.team_busy
            && if sheet == Sheet::Managers {
                n != self.initial_managers.len()
                    || selected.iter().any(|s| !self.initial_managers.contains(s))
            } else {
                n > 0
            };
        let visible: Vec<_> = choices
            .iter()
            .filter(|(_, id, name)| {
                name.to_lowercase().contains(&query) || id.to_lowercase().contains(&query)
            })
            .collect();
        let list = ui::components::list("member-choices")
            .h(px(284.))
            .when(visible.is_empty(), |v| {
                v.child(
                    div()
                        .mt(px(48.))
                        .text_center()
                        .text_color(rgb(SUBTEXT))
                        .child(t("暂无搜索结果")),
                )
            })
            .children(visible.into_iter().map(|(i, id, name)| {
                let checked = selected.contains(id);
                let key = id.clone();
                let mark = if transfer {
                    ui::components::radio(("radio", *i), "", checked)
                } else {
                    ui::components::checkbox(("check", *i), "", checked, self.team_busy)
                };
                ui::components::list_item(("member-action", *i), checked, 46.)
                    .action(format!("member-action-{i}"), name.clone(), !self.team_busy)
                    .flex_shrink_0()
                    .gap(px(6.))
                    .child(mark)
                    .child(self.user_avatar(id, name, 32.))
                    .child(div().flex_1().truncate().child(name.clone()))
                    .on_click(cx.listener(move |app, _, _, cx| app.toggle_picked_member(&key, cx)))
            }));
        let chosen = ui::components::list("member-chosen").h(px(284.)).children(
            selected.iter().enumerate().map(|(i, id)| {
                let name = choices
                    .iter()
                    .find(|(_, k, _)| k == id)
                    .map(|(_, _, s)| s)
                    .unwrap_or(id);
                let key = id.clone();
                ui::components::list_item(("member-remove", i), false, 46.)
                    .action(format!("member-remove-{i}"), name.clone(), !self.team_busy)
                    .flex_shrink_0()
                    .gap(px(8.))
                    .child(self.user_avatar(id, name, 32.))
                    .child(div().flex_1().truncate().child(name.clone()))
                    .child("×")
                    .on_click(cx.listener(move |app, _, _, cx| app.toggle_picked_member(&key, cx)))
            }),
        );
        div()
            .p(px(14.))
            .child(
                card()
                    .child(
                        row()
                            .items_start()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .child(self.member_search(cx))
                                    .child(list),
                            )
                            .child(
                                div()
                                    .w(px(200.))
                                    .child(
                                        row().child(tr_format!("已选择（{n}）", "Selected ({n})")),
                                    )
                                    .child(chosen),
                            ),
                    )
                    .child(
                        row()
                            .justify_end()
                            .child(
                                ui::button(
                                    "picker-cancel",
                                    t("取消"),
                                    ui::ButtonVariant::Default,
                                    ui::ButtonSize::Medium,
                                    self.team_busy,
                                    false,
                                )
                                .on_click(cx.listener(|app, _, _, cx| app.back_from_settings(cx))),
                            )
                            .child(self.button_with_enabled(
                                "picker-confirm",
                                t("确定"),
                                enabled,
                                cx,
                                Self::submit_members,
                            )),
                    ),
            )
            .into_any_element()
    }
    fn submit_members(&mut self, cx: &mut Context<Self>) {
        let Some(team) = self.store.directory.selected_team().cloned() else {
            return;
        };
        if self.team_busy {
            return;
        }
        let id = team.team_id.clone();
        let selected = self.team_selection.clone();
        let sheet = self.chat_settings;
        let mut changes = None;
        let invalid = |app: &mut Self, cx: &mut Context<Self>| {
            app.show_toast(ToastKind::Error, t("成员或权限已变更，请重新选择"), cx)
        };
        match sheet {
            Some(Sheet::Transfer) if selected.len() == 1 => {
                let action = TeamAction::Transfer(selected[0].clone());
                if self.store.team_request(&id, action.clone()).is_none() {
                    invalid(self, cx);
                    return;
                }
                self.confirm_team_action(action, cx);
                return;
            }
            Some(Sheet::Invite) if !selected.is_empty() => {
                if !selected.iter().all(|u| self.store.can_invite_to(&team, u)) {
                    invalid(self, cx);
                    return;
                }
            }
            Some(Sheet::Managers) => {
                changes = self
                    .store
                    .manager_update(&id, &self.initial_managers, &selected);
                if changes.is_none() {
                    invalid(self, cx);
                    return;
                }
            }
            _ => return,
        }
        self.team_busy = true;
        self.run_request(
            cx,
            async move {
                if let Some(update) = changes {
                    update.execute().await
                } else {
                    store::RootStore::invite_selected(team, selected)
                        .await
                        .map_err(|e| (false, e))
                }
            },
            move |app, result, cx| {
                app.team_busy = false;
                if app.store.directory.selected() == Some(&id) {
                    app.load_team_members(id, cx);
                    if app.chat_settings == sheet {
                        app.back_from_settings(cx);
                    }
                }
                match result {
                    Ok(()) => app.show_toast(
                        ToastKind::Success,
                        if sheet == Some(Sheet::Invite) {
                            t("邀请已发送")
                        } else {
                            t("修改群管理员成功")
                        },
                        cx,
                    ),
                    Err((true, e)) => app.show_toast(
                        ToastKind::Error,
                        tr_format!(
                            "已移除原管理员，添加新管理员失败：{e}",
                            "Previous managers removed. Adding new managers failed: {e}"
                        ),
                        cx,
                    ),
                    Err((false, e)) => app.show_toast(
                        ToastKind::Error,
                        tr_format!("群操作失败：{e}", "Team operation failed: {e}"),
                        cx,
                    ),
                }
            },
        );
    }
}
