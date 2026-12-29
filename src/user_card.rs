//! The card is independent of directory selection, including while viewing
//! group settings. Switching cards invalidates outstanding profile reads.
use super::*;

#[derive(Default)]
pub(super) struct Card {
    pub account: String,
    pub alias: String,
    pub menu: bool,
    saved: String,
    busy: bool,
    serial: u64,
}
impl Card {
    pub fn visible(&self) -> bool {
        !self.account.is_empty()
    }
}
impl ImKitApp {
    pub(super) fn open_card(&mut self, id: String, cx: &mut Context<Self>) {
        if id.is_empty() || id == self.store.account() {
            return;
        }
        self.chat_popup = None;
        if self.store.robots.get(&id).is_some() {
            self.open_robot(Some(id), cx);
            return;
        }
        let alias = self
            .store
            .directory
            .friend(&id)
            .map(|r| r.alias.clone())
            .unwrap_or_default();
        let serial = self.card.serial.wrapping_add(1);
        self.card = Card {
            account: id.clone(),
            saved: alias.clone(),
            serial,
            ..Default::default()
        };
        self.set_text_input_value("card-alias", alias, cx);
        if self.sdk_initialized {
            self.run_request(
                cx,
                async move { sdk::find_user(&id).await },
                move |app, result, _| {
                    if app.card.serial == serial
                        && let Ok(Some(user)) = result
                    {
                        app.store.directory.update_profile(user);
                    }
                },
            );
        }
        cx.notify()
    }
    pub(super) fn dismiss_card(&mut self, cx: &mut Context<Self>) {
        self.card = Card {
            serial: self.card.serial.wrapping_add(1),
            ..Default::default()
        };
        self.set_text_input_value("card-alias", "", cx);
        cx.notify()
    }
    pub(super) fn save_card_alias(&mut self, cx: &mut Context<Self>) {
        if !self.sdk_initialized
            || self.card.busy
            || !self.card.visible()
            || self.store.directory.friend(&self.card.account).is_none()
        {
            return;
        }
        let alias = self.card.alias.trim().to_string();
        if alias == self.card.saved {
            return;
        }
        let serial = self.card.serial;
        let id = self.card.account.clone();
        self.card.busy = true;
        self.run_request(
            cx,
            async move {
                let result = ContactStore::save_alias(&id, &alias).await;
                (id, alias, result)
            },
            move |app, (id, alias, result), cx| {
                if app.card.serial == serial {
                    app.card.busy = false
                }
                if result.is_err() {
                    app.show_toast(ToastKind::Error, t("保存备注失败"), cx);
                    return;
                }
                app.store.set_alias(&id, alias.clone());
                app.update_chat_placeholder(cx);
                if app.card.serial == serial {
                    app.card.saved = alias;
                    app.save_card_alias(cx);
                }
            },
        );
    }
    pub(super) fn header_avatar(&self, id: &str, title: &str, cx: &Context<Self>) -> AnyElement {
        let peer = parse_conversation_id(id)
            .filter(|(kind, account)| {
                *kind == nim::ConversationType::P2P && *account != self.store.account()
            })
            .map(|(_, s)| s.to_owned());
        div()
            .id("chat-header-avatar")
            .action("chat-header-avatar", t("查看名片"), peer.is_some())
            .when_some(peer, |v, account| {
                v.cursor_pointer()
                    .on_click(cx.listener(move |a, _, _, cx| a.open_card(account.clone(), cx)))
            })
            .child(self.conversation_avatar(id, title, 36.))
            .into_any_element()
    }
    fn card_action(&mut self, cx: &mut Context<Self>) {
        if self.card.busy {
            return;
        }
        let id = self.card.account.clone();
        if let Some(friend) = self.store.directory.friend(&id) {
            let title = friend.title.clone();
            self.save_card_alias(cx);
            self.dismiss_card(cx);
            if self.store.messages.selected()
                != Some(&p2p_conversation_id(self.store.account(), &id))
                || self.page != Page::Conversations
            {
                self.open_contact_chat(id, title, cx);
            }
        } else if !id.is_empty() {
            self.card.busy = true;
            let serial = self.card.serial;
            self.run_request(
                cx,
                async move { sdk::request_friend(&id).await },
                move |a, result, cx| {
                    if a.card.serial != serial {
                        return;
                    }
                    a.card.busy = false;
                    match result {
                        Ok(()) => {
                            a.dismiss_card(cx);
                            a.load_contacts_after_login(cx);
                            a.show_toast(ToastKind::Success, t("好友申请已发送"), cx)
                        }
                        Err(e) => a.show_toast(
                            ToastKind::Error,
                            tr_format!("好友申请失败：{e}", "Friend request failed: {e}"),
                            cx,
                        ),
                    }
                },
            )
        }
        cx.notify();
    }
    pub(super) fn user_card(&self, cx: &Context<Self>) -> AnyElement {
        let id = &self.card.account;
        let friend = self.store.directory.friend(id);
        let user = self.store.directory.profile(id);
        let name = user
            .and_then(|u| u.name.as_deref())
            .or_else(|| friend.and_then(|f| f.nickname.as_deref()))
            .filter(|n| !n.is_empty())
            .unwrap_or(id);
        let url = user
            .and_then(|u| u.avatar.as_deref())
            .or_else(|| friend.and_then(|f| f.avatar.as_deref()));
        let blocked = self.store.directory.block_list().contains(id);
        let gender = match user.and_then(|u| u.gender) {
            Some(1) => t("男"),
            Some(2) => t("女"),
            _ => t("未知"),
        };
        let line = |label: &'static str| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .py(px(8.))
                .px(px(10.))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(rgb(0x666666))
                        .child(label),
                )
        };
        let info = div()
            .px(px(20.))
            .pb(px(20.))
            .mt(px(-20.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(15.))
                    .mb(px(10.))
                    .child(
                        div()
                            .bg(rgb(PANEL))
                            .rounded_full()
                            .p(px(3.))
                            .shadow_sm()
                            .child(avatar(id, name, url, 60.)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .text_size(px(18.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(name.to_owned()),
                    ),
            )
            .when(friend.is_some(), |v| {
                v.child(
                    line(t("备注")).child(
                        div()
                            .flex()
                            .w(px(180.))
                            .child(self.dialog_input("card-alias", cx)),
                    ),
                )
            })
            .children(
                [
                    (t("账号"), id.as_str()),
                    (t("性别"), gender),
                    (
                        t("手机"),
                        user.and_then(|u| u.mobile.as_deref()).unwrap_or_default(),
                    ),
                    (
                        t("邮箱"),
                        user.and_then(|u| u.email.as_deref()).unwrap_or_default(),
                    ),
                    (
                        t("签名"),
                        user.and_then(|u| u.sign.as_deref()).unwrap_or_default(),
                    ),
                ]
                .into_iter()
                .map(|(label, value)| {
                    line(label).child(div().max_w(px(180.)).truncate().child(value.to_owned()))
                }),
            )
            .child(
                ui::button(
                    "card-action",
                    if friend.is_some() {
                        t("发消息")
                    } else {
                        t("添加好友")
                    },
                    ui::ButtonVariant::Primary,
                    ui::ButtonSize::Large,
                    self.card.busy,
                    false,
                )
                .w_full()
                .mt(px(16.))
                .on_click(cx.listener(|a, _, _, cx| a.card_action(cx))),
            );
        let panel = div()
            .id("user-card-panel")
            .action("user-card-panel", t("用户名片"), false)
            .relative()
            .w(px(350.))
            .max_h_full()
            .overflow_y_scroll()
            .rounded(px(8.))
            .bg(rgb(PANEL))
            .shadow_lg()
            .occlude()
            .text_color(rgb(0x333333))
            .text_size(px(14.))
            .line_height(px(22.))
            .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
            .child(div().h(px(90.)).bg(gpui::linear_gradient(
                135.,
                gpui::linear_color_stop(rgb(0x667eea), 0.),
                gpui::linear_color_stop(rgb(0x764ba2), 1.),
            )))
            .child(info)
            .when(friend.is_some(), |v| {
                v.child(
                    div()
                        .id("card-more")
                        .action("card-more", t("更多操作"), true)
                        .absolute()
                        .top(px(12.))
                        .right(px(12.))
                        .cursor_pointer()
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(32.))
                        .hover(|s| s.bg(rgba(0x0000000d)))
                        .child(electron_img("icon-more-white.png").size(px(16.)))
                        .on_click(cx.listener(|app, _, _, cx| {
                            cx.stop_propagation();
                            app.card.menu = !app.card.menu;
                            cx.notify()
                        })),
                )
            })
            .when(self.card.menu && friend.is_some(), |v| {
                v.child(
                    ui::components::menu("card-menu")
                        .absolute()
                        .right(px(12.))
                        .top(px(46.))
                        .w(px(132.))
                        .occlude()
                        .children(
                            [
                                (
                                    "card-block",
                                    if blocked {
                                        t("移出黑名单")
                                    } else {
                                        t("加入黑名单")
                                    },
                                    "icon-lahei.png",
                                ),
                                ("card-delete", t("删除好友"), "icon-delete.png"),
                            ]
                            .into_iter()
                            .map(|(key, label, icon)| {
                                let account = id.clone();
                                div()
                                    .id(key)
                                    .action(key, label, true)
                                    .cursor_pointer()
                                    .px(px(8.))
                                    .py(px(5.))
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .hover(|s| s.bg(rgb(0xf5f5f5)))
                                    .child(electron_img(icon).size(px(14.)))
                                    .child(label)
                                    .on_click(cx.listener(move |app, _, _, cx| {
                                        app.card.menu = false;
                                        app.request_confirm(
                                            if key == "card-delete" {
                                                ConfirmAction::DeleteFriend(account.clone())
                                            } else {
                                                ConfirmAction::BlockFriend(
                                                    account.clone(),
                                                    !blocked,
                                                )
                                            },
                                            cx,
                                        );
                                    }))
                            }),
                        ),
                )
            });
        ui::modal_backdrop("user-card-overlay")
            .occlude()
            .items_start()
            .pt(px(80.))
            .pb(px(16.))
            .bg(rgba(0))
            .on_click(cx.listener(|app, _, _, cx| {
                app.save_card_alias(cx);
                app.dismiss_card(cx)
            }))
            .child(panel)
            .into_any_element()
    }
}
