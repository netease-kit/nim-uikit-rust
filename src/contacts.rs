//! Contacts, verification and group creation shared by the header and contact list.
use super::*;
use unicode_segmentation::UnicodeSegmentation;

pub(crate) const TEAM_AVATARS: [&str; 5] = [
    "https://yx-web-nosdn.netease.im/common/2425b4cc058e5788867d63c322feb7ac/groupAvatar1.png",
    "https://yx-web-nosdn.netease.im/common/62c45692c9771ab388d43fea1c9d2758/groupAvatar2.png",
    "https://yx-web-nosdn.netease.im/common/d1ed3c21d3f87a41568d17197760e663/groupAvatar3.png",
    "https://yx-web-nosdn.netease.im/common/e677d8551deb96723af2b40b821c766a/groupAvatar4.png",
    "https://yx-web-nosdn.netease.im/common/fd6c75bb6abca9c810d1292e66d5d87e/groupAvatar5.png",
];

impl ImKitApp {
    pub(super) fn open_add_friend_modal(&mut self, cx: &mut Context<Self>) {
        self.add_menu_open = false;
        self.close_add_friend_modal(cx);
        self.add_friend_modal_open = true;
    }

    pub(super) fn close_add_friend_modal(&mut self, cx: &mut Context<Self>) {
        self.add_friend_modal_open = false;
        self.store.friend_lookup.clear();
        self.set_text_input_value("add-friend-search-input", "", cx);
        cx.notify();
    }
    pub(super) fn search_add_friend(&mut self, cx: &mut Context<Self>) {
        let account = self.add_friend_search.trim().to_owned();
        let Some(revision) = self.store.begin_friend_search(&account) else {
            cx.notify();
            return;
        };
        self.run_request(
            cx,
            async move { sdk::find_user(&account).await },
            move |app, result, _| {
                app.store
                    .friend_lookup
                    .accept_user(&app.store.directory, revision, result);
            },
        );
        cx.notify();
    }

    fn apply_add_friend(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.store.friend_lookup.result().cloned() else {
            return;
        };
        if self.store.directory.friend(&target.id).is_some() {
            self.close_add_friend_modal(cx);
            self.open_contact_chat(target.id, target.title, cx);
            return;
        }
        let Some(revision) = self.store.friend_lookup.begin_application() else {
            return;
        };
        self.run_request(
            cx,
            async move { sdk::request_friend(&target.id).await },
            move |app, result, cx| {
                let current = app.store.friend_lookup.finish(revision);
                match result {
                    Ok(()) => {
                        if current {
                            app.close_add_friend_modal(cx);
                        }
                        app.load_contacts_after_login(cx);
                        app.show_toast(ToastKind::Success, t("好友申请已发送"), cx);
                    }
                    Err(e) => app.show_toast(
                        ToastKind::Error,
                        tr_format!("好友申请失败：{e}", "Friend request failed: {e}"),
                        cx,
                    ),
                }
            },
        );
        cx.notify();
    }

    pub(super) fn open_create_team_modal(&mut self, cx: &mut Context<Self>) {
        if self.create_team_busy {
            return;
        }
        self.close_create_team_modal(cx);
        self.add_menu_open = false;
        self.create_team_modal_open = true;
    }

    pub(super) fn close_create_team_modal(&mut self, cx: &mut Context<Self>) {
        self.create_team_modal_open = false;
        self.create_discussion = false;
        self.create_team_selected.clear();
        self.create_team_avatar = 0;
        self.set_text_input_value("create-team-search-input", "", cx);
        self.set_text_input_value("create-team-name-input", "", cx);
        cx.notify();
    }

    pub(super) fn can_invite_friend(&self, id: &str) -> bool {
        id != self.store.account()
            && !self.store.directory.block_list().iter().any(|a| a == id)
            && self.store.directory.friend(id).is_some()
    }

    fn toggle_member(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.create_team_busy {
            return;
        }
        if self.create_team_selected.iter().any(|a| a == id) {
            self.create_team_selected.retain(|a| a != id);
        } else if self.create_team_selected.len() >= 200 {
            self.show_toast(ToastKind::Info, t("最多选择 200 位好友"), cx);
        } else if self.can_invite_friend(id) {
            self.create_team_selected.push(id.to_owned());
        }
        cx.notify();
    }

    pub(super) fn proposed_team_name(&self) -> String {
        let name = self.create_team_name.trim();
        let owner = if self.store.settings.profile().name.is_empty() {
            self.store.account()
        } else {
            &self.store.settings.profile().name
        };
        let text = if name.is_empty() {
            std::iter::once(owner)
                .chain(
                    self.create_team_selected
                        .iter()
                        .filter_map(|id| self.store.directory.friend(id))
                        .map(|c| c.title.as_str()),
                )
                .collect::<Vec<_>>()
                .join("、")
        } else {
            name.to_owned()
        };
        text.graphemes(true).take(30).collect()
    }

    fn create_selected_team(&mut self, cx: &mut Context<Self>) {
        if self.create_team_busy {
            return;
        }
        let members = self.create_team_selected.clone();
        if !(1..=200).contains(&members.len())
            || !members.iter().all(|id| self.can_invite_friend(id))
        {
            self.show_toast(ToastKind::Info, t("请选择 1 至 200 位好友"), cx);
            return;
        }
        let discussion = self.create_discussion;
        let kind = if discussion {
            t("讨论组")
        } else {
            t("群组")
        };
        let name = self.proposed_team_name();
        let avatar = TEAM_AVATARS[self.create_team_avatar].to_owned();
        let owner = self.store.account().to_owned();
        self.create_team_busy = true;
        let weak = self.session_handle(cx);
        cx.spawn(async move |_, cx| {
            let result = sdk::create_team(name, Some(avatar), &members, discussion).await;
            weak.update(cx, |app, cx| {
                if app.store.account() != owner {
                    return;
                }
                app.create_team_busy = false;
                match result {
                    Ok(result) => {
                        let contact = ContactRow::from_team(&result.team);
                        app.store.directory.upsert(contact.clone());
                        if app.create_team_modal_open {
                            app.close_create_team_modal(cx);
                            app.open_chat(
                                contact.conversation_id(&owner),
                                contact.id,
                                contact.title,
                                cx,
                            );
                        }
                        if result.failed_list.is_empty() {
                            app.show_toast(
                                ToastKind::Success,
                                tr_format!("创建{kind}成功", "{kind} created"),
                                cx,
                            );
                        } else {
                            app.show_toast(
                                ToastKind::Error,
                                tr_format!(
                                    "{kind}已创建，{} 人邀请失败",
                                    "{kind} created. Invitations failed: {}",
                                    result.failed_list.len()
                                ),
                                cx,
                            );
                        }
                    }
                    Err(e) => app.show_toast(
                        ToastKind::Error,
                        tr_format!("创建{kind}失败：{e}", "Failed to create {kind}: {e}"),
                        cx,
                    ),
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn team_details(&self, contact: &ContactRow, cx: &Context<Self>) -> AnyElement {
        let Some(team) = contact.team.as_ref() else {
            return div().into_any_element();
        };
        let chat = contact.clone();
        let store::TeamAccess {
            owner,
            manager,
            edit: editable,
            invite,
        } = self.store.team_access(team);
        let target = self.store.directory.members().iter().find(|m| {
            m.account_id == self.team_member_account.trim()
                && m.account_id != self.store.account()
                && m.member_role != Some(TeamMemberRole::Owner)
        });
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .text_size(px(14.))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        self.button("open-team-chat", t("发消息"), cx, move |app, cx| {
                            app.open_chat(
                                chat.conversation_id(app.store.account()),
                                chat.id.clone(),
                                chat.title.clone(),
                                cx,
                            )
                        }),
                    )
                    .when(!owner, |row| {
                        row.child(self.button("leave-team", t("退出群组"), cx, |app, cx| {
                            if let Some(id) = app.store.directory.selected().map(str::to_owned) {
                                app.request_confirm(ConfirmAction::LeaveTeam(id), cx)
                            }
                        }))
                    }),
            )
            .when(editable, |col| {
                col.child(self.dialog_input("team-name", cx))
                    .child(self.dialog_input("team-intro", cx))
                    .child(self.dialog_input("team-announcement", cx))
                    .child(self.button(
                        "update-team-info",
                        t("保存群资料"),
                        cx,
                        Self::update_selected_team,
                    ))
            })
            .when(!editable, |col| {
                col.children(
                    [
                        (t("群简介"), team.intro.as_deref()),
                        (t("群公告"), team.announcement.as_deref()),
                    ]
                    .map(|(label, text)| {
                        div().child(format!(
                            "{label}　{}",
                            text.filter(|t| !t.is_empty()).unwrap_or(t("暂无"))
                        ))
                    }),
                )
            })
            .child(div().child(tr_format!(
                "群成员（{}）",
                "Team members ({})",
                self.store.directory.members().len()
            )))
            .when(invite || manager, |col| {
                col.child(self.dialog_input("team-member-account", cx))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .flex_wrap()
                            .when(invite, |row| {
                                row.child(self.button_with_enabled(
                                    "invite-team-member",
                                    t("邀请成员"),
                                    !self.team_member_account.trim().is_empty()
                                        && !self.store.directory.members().iter().any(|m| {
                                            m.account_id == self.team_member_account.trim()
                                        }),
                                    cx,
                                    |app, cx| app.change_member(MemberAction::Invite, cx),
                                ))
                            })
                            .when(manager, |row| {
                                row.child(self.button_with_enabled(
                                    "kick-team-member",
                                    t("移出成员"),
                                    target.is_some_and(|m| {
                                        owner || m.member_role == Some(TeamMemberRole::Normal)
                                    }),
                                    cx,
                                    |app, cx| {
                                        app.confirm_team_action(
                                            TeamAction::Kick(app.team_member_account.trim().into()),
                                            cx,
                                        )
                                    },
                                ))
                            })
                            .when(
                                owner && self.store.settings.preferences.team_managers,
                                |row| {
                                    row.child(self.button_with_enabled(
                                        "toggle-team-member-role",
                                        if target.is_some_and(|m| {
                                            m.member_role == Some(TeamMemberRole::Manager)
                                        }) {
                                            t("取消管理员")
                                        } else {
                                            t("设为管理员")
                                        },
                                        target.is_some(),
                                        cx,
                                        Self::toggle_team_member_role,
                                    ))
                                },
                            ),
                    )
            })
            .child(
                div()
                    .id("team-members")
                    .max_h(px(220.))
                    .overflow_y_scroll()
                    .children(self.store.directory.members().iter().enumerate().map(
                        |(index, m)| {
                            let id = m.account_id.clone();
                            let name = m
                                .team_nick
                                .as_deref()
                                .filter(|s| !s.is_empty())
                                .unwrap_or(&id)
                                .to_owned();
                            let role = match m.member_role {
                                Some(TeamMemberRole::Owner) => t("群主"),
                                Some(TeamMemberRole::Manager) => t("管理员"),
                                _ => t("成员"),
                            };
                            div()
                                .id(("team-member", index))
                                .action(
                                    format!("team-member-{index}"),
                                    format!("{name} {role}"),
                                    manager || invite,
                                )
                                .flex()
                                .items_center()
                                .justify_between()
                                .h(px(38.))
                                .px(px(10.))
                                .when(manager || invite, |row| {
                                    row.cursor_pointer()
                                        .hover(|s| s.bg(rgb(PANEL_MUTED)))
                                        .on_click(cx.listener(move |app, _, _, cx| {
                                            app.set_text_input_value(
                                                "team-member-account",
                                                id.clone(),
                                                cx,
                                            )
                                        }))
                                })
                                .gap(px(8.))
                                .child(self.user_avatar(&m.account_id, &name, 28.))
                                .child(div().flex_1().truncate().child(name))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(rgb(SUBTEXT))
                                        .child(role),
                                )
                        },
                    )),
            )
            .into_any_element()
    }

    fn dialog(&self, kind: ContactDialog, body: AnyElement, cx: &Context<Self>) -> AnyElement {
        let (title, width, height, submit, caption, disabled, cancel): (
            &str,
            f32,
            f32,
            &str,
            &str,
            bool,
            &str,
        ) = match kind {
            ContactDialog::Friend => (
                t("添加好友"),
                500.,
                280.,
                "search-add-friend",
                t("搜索"),
                self.store.friend_lookup.busy() || self.add_friend_search.trim().is_empty(),
                "cancel-add-friend",
            ),
            ContactDialog::Create => (
                if self.create_discussion {
                    t("创建讨论组")
                } else {
                    t("创建群组")
                },
                900.,
                610.,
                "confirm-create-team",
                if self.create_team_busy {
                    t("创建中…")
                } else {
                    t("创建")
                },
                self.create_team_busy || self.create_team_selected.is_empty(),
                "cancel-create-team",
            ),
            ContactDialog::Join => (
                t("加入群组"),
                500.,
                260.,
                "confirm-join-team",
                t("查找"),
                self.join_team_id.trim().is_empty() || self.store.team_lookup.busy(),
                "cancel-join-team",
            ),
        };
        let close = move |app: &mut Self, cx: &mut Context<Self>| match kind {
            ContactDialog::Friend => app.close_add_friend_modal(cx),
            ContactDialog::Create => app.close_create_team_modal(cx),
            ContactDialog::Join => app.close_join_team_modal(cx),
        };
        ui::modal_backdrop("contact-dialog")
            .occlude()
            .when(kind != ContactDialog::Create, |mask| {
                mask.justify_start().flex_col().pt(px(100.))
            })
            .on_click(cx.listener(move |app, _, _, cx| close(app, cx)))
            .child(
                div()
                    .id("contact-dialog-panel")
                    .flex()
                    .flex_col()
                    .rounded(px(6.))
                    .shadow_lg()
                    .bg(rgb(PANEL))
                    .w(px(width))
                    .h(px(height))
                    .max_w(gpui::relative(0.9))
                    .max_h(gpui::relative(0.9))
                    .text_size(px(14.))
                    .text_color(rgb(0x333333))
                    .px(px(20.))
                    .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_between()
                            .h(px(56.))
                            .child(
                                div()
                                    .text_color(rgb(0))
                                    .text_size(px(16.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .child(title),
                            )
                            .child(
                                ui::components::icon_button("close-contact-dialog", "×", false)
                                    .action("close-contact-dialog", t("关闭"), true)
                                    .text_size(px(22.))
                                    .text_color(rgb(0x999999))
                                    .on_click(cx.listener(move |app, _, _, cx| close(app, cx))),
                            ),
                    )
                    .child(div().flex_1().min_h(px(0.)).child(body))
                    .when(
                        kind != ContactDialog::Join || self.store.team_lookup.result().is_none(),
                        |panel| {
                            panel.child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .justify_end()
                                    .gap(px(12.))
                                    .pt(px(12.))
                                    .pb(px(20.))
                                    .child(
                                        ui::button(
                                            cancel,
                                            t("取消"),
                                            ui::ButtonVariant::Default,
                                            ui::ButtonSize::Small,
                                            false,
                                            false,
                                        )
                                        .px(px(16.))
                                        .rounded(px(4.))
                                        .border_color(rgb(0xd9d9d9))
                                        .on_click(cx.listener(move |app, _, _, cx| close(app, cx))),
                                    )
                                    .child(
                                        ui::button(
                                            submit,
                                            caption,
                                            ui::ButtonVariant::Primary,
                                            ui::ButtonSize::Small,
                                            disabled,
                                            false,
                                        )
                                        .px(px(16.))
                                        .rounded(px(4.))
                                        .when(!disabled, |btn| btn.bg(rgb(0x1890ff)))
                                        .on_click(
                                            cx.listener(move |app, _, _, cx| {
                                                if disabled {
                                                    return;
                                                }
                                                match kind {
                                                    ContactDialog::Friend => {
                                                        app.search_add_friend(cx)
                                                    }
                                                    ContactDialog::Create => {
                                                        app.create_selected_team(cx)
                                                    }
                                                    ContactDialog::Join => app.join_team_quick(cx),
                                                }
                                            }),
                                        ),
                                    ),
                            )
                        },
                    ),
            )
            .into_any_element()
    }

    pub(super) fn render_join_team_modal(&self, cx: &Context<Self>) -> AnyElement {
        self.dialog(
            ContactDialog::Join,
            div()
                .pt(px(20.))
                .child(self.dialog_input("join-team-id-input", cx))
                .when(!self.store.team_lookup.error().is_empty(), |v| {
                    v.child(
                        div()
                            .mt(px(20.))
                            .text_center()
                            .text_color(rgb(0xf24957))
                            .child(t(self.store.team_lookup.error()).to_owned()),
                    )
                })
                .when_some(self.store.team_lookup.result(), |v, r| {
                    let joined = self.joined_team(&r.id).is_some();
                    let private = !joined
                        && r.team
                            .as_ref()
                            .is_some_and(|t| t.join_mode == nim::TeamJoinMode::Private);
                    let label = if joined {
                        t("去聊天")
                    } else if private {
                        t("仅限邀请")
                    } else {
                        t("添加")
                    };
                    let busy = self.store.team_lookup.busy();
                    v.child(
                        div()
                            .mt(px(20.))
                            .p(px(10.))
                            .rounded(px(8.))
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(avatar(&r.id, &r.title, r.avatar.as_deref(), 40.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .text_size(px(14.))
                                    .child(
                                        div().truncate().text_color(rgb(0)).child(r.title.clone()),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_color(rgb(0x666666))
                                            .child(r.id.clone()),
                                    ),
                            )
                            .child(
                                ui::button(
                                    "confirm-join-team",
                                    label,
                                    ui::ButtonVariant::Primary,
                                    ui::ButtonSize::Small,
                                    private,
                                    busy,
                                )
                                .rounded(px(4.))
                                .when(!private && !busy, |btn| {
                                    btn.bg(rgb(0x1890ff)).on_click(
                                        cx.listener(|app, _, _, cx| app.join_team_quick(cx)),
                                    )
                                }),
                            ),
                    )
                })
                .into_any_element(),
            cx,
        )
    }

    pub(super) fn render_add_friend_modal(&self, cx: &Context<Self>) -> AnyElement {
        let body = div()
            .pt(px(20.))
            .child(self.dialog_input("add-friend-search-input", cx))
            .when(!self.store.friend_lookup.error().is_empty(), |view| {
                view.child(
                    div()
                        .mt(px(30.))
                        .text_center()
                        .text_color(rgb(0xf24957))
                        .child(ui::i18n::diagnostic(self.store.friend_lookup.error())),
                )
            })
            .when_some(self.store.friend_lookup.result(), |view, user| {
                let friend = self.store.directory.friend(&user.id).is_some();
                let pending = !friend
                    && self.store.directory.friend_requests().iter().any(|r| {
                        r.applicant_account_id == self.store.account()
                            && r.recipient_account_id == user.id
                            && r.status == nim::FriendAddApplicationStatus::Init
                    });
                let disabled = pending || self.store.friend_lookup.busy();
                view.child(
                    div()
                        .flex()
                        .items_center()
                        .mx(px(10.))
                        .mt(px(20.))
                        .gap(px(15.))
                        .child(avatar(&user.id, &user.title, user.avatar.as_deref(), 40.))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(16.))
                                        .child(user.title.clone()),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_color(rgb(0xb5b6b8))
                                        .child(user.id.clone()),
                                ),
                        )
                        .child(
                            ui::button(
                                if friend {
                                    "add-friend-chat"
                                } else {
                                    "add-friend-apply"
                                },
                                if friend {
                                    t("去聊天")
                                } else if pending {
                                    t("已申请")
                                } else {
                                    t("添加")
                                },
                                ui::ButtonVariant::Primary,
                                ui::ButtonSize::Small,
                                disabled,
                                false,
                            )
                            .w(px(70.))
                            .rounded(px(4.))
                            .on_click(cx.listener(
                                move |app, _, _, cx| {
                                    if !disabled {
                                        app.apply_add_friend(cx)
                                    }
                                },
                            )),
                        ),
                )
            });
        self.dialog(ContactDialog::Friend, body.into_any_element(), cx)
    }

    fn friend_picker_row(
        &self,
        index: usize,
        contact: &ContactRow,
        chosen: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let selected = self.create_team_selected.contains(&contact.id);
        let id = contact.id.clone();
        let key = if chosen {
            "remove-member"
        } else {
            "pick-member"
        };
        div()
            .id((key, index))
            .action(
                format!("{key}-{index}"),
                contact.title.clone(),
                !self.create_team_busy,
            )
            .h(px(48.))
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(4.))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(PANEL_MUTED)))
            .on_click(cx.listener(move |app, _, _, cx| app.toggle_member(&id, cx)))
            .when(!chosen, |row| {
                row.child(
                    div()
                        .size(px(16.))
                        .rounded(px(3.))
                        .border_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .border_color(rgb(if selected { BLUE } else { 0xD9D9D9 }))
                        .bg(rgb(if selected { BLUE } else { PANEL }))
                        .text_color(rgb(PANEL))
                        .text_size(px(12.))
                        .child(if selected { "✓" } else { "" }),
                )
            })
            .child(avatar(
                &contact.id,
                contact.nickname.as_deref().unwrap_or(&contact.title),
                contact.avatar.as_deref(),
                32.,
            ))
            .child(div().flex_1().truncate().child(contact.title.clone()))
            .when(chosen, |row| {
                row.child(div().text_color(rgb(SUBTEXT)).child("×"))
            })
            .into_any_element()
    }

    pub(super) fn render_create_team_modal(&self, cx: &Context<Self>) -> AnyElement {
        let query = self.create_team_search.trim().to_lowercase();
        let available = self
            .store
            .directory
            .rows()
            .iter()
            .filter(|c| {
                c.kind == "好友"
                    && c.id != self.store.account()
                    && !self.store.directory.block_list().contains(&c.id)
                    && (query.is_empty()
                        || c.title.to_lowercase().contains(&query)
                        || c.id.to_lowercase().contains(&query))
            })
            .collect::<Vec<_>>();
        let label = |text: &'static str| {
            div()
                .w(px(80.))
                .text_right()
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(text)
        };
        let header = || {
            div()
                .flex_shrink_0()
                .h(px(34.))
                .mb(px(12.))
                .border_b_1()
                .border_color(rgb(0xf0f0f0))
                .pl(px(18.))
        };
        let body = div()
            .size_full()
            .flex()
            .flex_col()
            .pt(px(12.))
            .gap(px(20.))
            .when(!self.create_discussion, |body| {
                body.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(label(t("群名称")))
                        .child(
                            div()
                                .w(px(500.))
                                .child(self.dialog_input("create-team-name-input", cx)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(label(t("群头像")))
                        .children((0..TEAM_AVATARS.len()).map(|index| {
                            let selected = self.create_team_avatar == index;
                            div()
                                .id(("team-avatar", index))
                                .action(
                                    format!("team-avatar-{index}"),
                                    tr_format!("群头像 {}", "Team avatar {}", index + 1),
                                    true,
                                )
                                .size(px(40.))
                                .rounded_full()
                                .overflow_hidden()
                                .border_2()
                                .border_color(if selected { rgb(0x1492d1) } else { rgba(0) })
                                .cursor_pointer()
                                .hover(|s| s.border_color(rgb(0x1492d1)))
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    app.create_team_avatar = index;
                                    cx.notify();
                                }))
                                .child(avatar("", "", Some(TEAM_AVATARS[index]), 36.))
                        })),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .px(px(20.))
                    .flex()
                    .gap(px(20.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .child(header().child(t("选择好友")))
                            .child(self.dialog_input("create-team-search-input", cx))
                            .child(
                                div()
                                    .id("available-members")
                                    .mt(px(8.))
                                    .flex_1()
                                    .min_h(px(0.))
                                    .overflow_y_scroll()
                                    .when(available.is_empty(), |list| {
                                        list.child(
                                            div()
                                                .text_center()
                                                .mt(px(36.))
                                                .text_color(rgb(SUBTEXT))
                                                .child(if query.is_empty() {
                                                    t("暂无好友")
                                                } else {
                                                    t("未找到好友")
                                                }),
                                        )
                                    })
                                    .children(available.into_iter().enumerate().map(
                                        |(index, c)| self.friend_picker_row(index, c, false, cx),
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .child(
                                header().flex().items_start().child(
                                    div()
                                        .bg(rgb(0xf0f0f0))
                                        .rounded(px(10.))
                                        .px(px(8.))
                                        .py(px(2.))
                                        .text_size(px(12.))
                                        .text_color(rgb(0x666666))
                                        .child(tr_format!(
                                            "已选: {} 人",
                                            "Selected: {}",
                                            self.create_team_selected.len()
                                        )),
                                ),
                            )
                            .child(
                                div()
                                    .id("chosen-members")
                                    .flex_1()
                                    .min_h(px(0.))
                                    .overflow_y_scroll()
                                    .children(
                                        self.create_team_selected
                                            .iter()
                                            .filter_map(|id| self.store.directory.friend(id))
                                            .enumerate()
                                            .map(|(index, c)| {
                                                self.friend_picker_row(index, c, true, cx)
                                            }),
                                    ),
                            ),
                    ),
            );
        self.dialog(ContactDialog::Create, body.into_any_element(), cx)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum ContactDialog {
    Friend,
    Create,
    Join,
}
