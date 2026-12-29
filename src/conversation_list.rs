//! Electron Conversation/conversation-item.vue dimensions and presence state.
use super::*;
use model::ConversationRow;

impl ImKitApp {
    pub(super) fn refresh_presence(&mut self, cx: &mut Context<Self>) {
        if !self.sdk_initialized {
            return;
        }
        let receipts = self.store.conversations.receipt_requests();
        if !receipts.is_empty() {
            self.run_request(
                cx,
                ConversationStore::load_receipts(receipts),
                |app, results, _| {
                    for (chat, time, result) in results {
                        app.store.conversations.finish_receipt(&chat, time, result);
                        if app.store.messages.selected() == Some(&chat) {
                            app.store
                                .messages
                                .mark_peer_read(app.store.conversations.peer_read_time(&chat));
                        }
                    }
                },
            );
        }
        #[cfg(test)]
        let peers = std::env::var("NIM_TEST_ACCOUNTS").unwrap_or_default();
        let requests = self.store.presence_requests(|_id| {
            #[cfg(test)]
            {
                peers.split(',').any(|p| p == _id)
            }
            #[cfg(not(test))]
            {
                true
            }
        });
        for watch in requests {
            self.run_request(
                cx,
                async move {
                    let failed = watch.subscribe().await.ok();
                    (watch, failed)
                },
                |app, (watch, failed), _| app.store.presence.finish(watch, failed),
            )
        }
    }
    pub(super) fn peer_status(&self, id: &str) -> Option<(bool, &'static str)> {
        let (kind, peer) = parse_conversation_id(id)?;
        if kind != nim::ConversationType::P2P || peer == self.store.account() {
            return None;
        }
        Some((
            self.store.presence.online(peer),
            t(self.store.presence.label(peer)),
        ))
    }
    pub(super) fn update_chat_placeholder(&self, cx: &mut Context<Self>) {
        let Some(chat) = self.store.messages.selected() else {
            return;
        };
        let Some((kind, id)) = parse_conversation_id(chat) else {
            return;
        };
        let name = self
            .store
            .robots
            .for_chat(chat)
            .map(|r| r.name.as_str())
            .or_else(|| {
                self.store
                    .directory
                    .rows()
                    .iter()
                    .find(|c| c.id == id && c.conversation_id(self.store.account()) == chat)
                    .map(|c| c.title.as_str())
            })
            .or_else(|| self.store.conversations.get(chat).map(|c| c.title.as_str()))
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(id);
        let mut label = String::from(t("发送给 "));
        if kind == nim::ConversationType::P2P && name.chars().count() > 15 {
            label.extend(name.chars().take(15));
            label.push_str("...");
        } else {
            label.push_str(name)
        }
        self.text_inputs["message-composer"]
            .clone()
            .update(cx, |editor, cx| editor.set_placeholder(label, cx));
    }
    pub(super) fn conversation_row(
        &self,
        index: usize,
        item: &ConversationRow,
        cx: &Context<Self>,
    ) -> AnyElement {
        let selected = self.store.messages.selected() == Some(item.id.as_str());
        let bot = self.store.robots.for_chat(&item.id);
        let title = bot
            .map(|r| &r.name)
            .or_else(|| {
                let (ty, id) = parse_conversation_id(&item.id)?;
                (ty == nim::ConversationType::P2P)
                    .then(|| self.store.directory.friend(id).map(|c| &c.title))
                    .flatten()
            })
            .unwrap_or(&item.title);
        let unread = item.unread > 0 && !(bot.is_some() && selected);
        let badge = if item.unread > 99 {
            "99+".to_owned()
        } else {
            item.unread.to_string()
        };
        let image = div()
            .id(("conversation-avatar", index))
            .when_some(bot, |v, bot| {
                let account = bot.id.clone();
                v.action(
                    format!("conversation-avatar-{index}"),
                    t("机器人名片"),
                    true,
                )
                .on_click(cx.listener(move |app, _, _, cx| {
                    cx.stop_propagation();
                    app.open_robot(Some(account.clone()), cx)
                }))
            })
            .relative()
            .size(px(36.))
            .flex_shrink_0()
            .child(self.conversation_avatar(&item.id, title, 36.))
            .when_some(self.peer_status(&item.id), |v, (online, label)| {
                v.child(
                    div()
                        .id(("peer-status", index))
                        .action(format!("peer-status-{index}"), label, false)
                        .absolute()
                        .bottom(px(-2.))
                        .right(px(-2.))
                        .size(px(12.))
                        .rounded_full()
                        .border_2()
                        .border_color(rgb(PANEL))
                        .bg(rgb(if online { 0x84ed85 } else { 0xd4d9da })),
                )
            })
            .when(unread, |v| {
                v.child(
                    div()
                        .id(("badge", index))
                        .action(
                            format!("unread-{index}"),
                            if item.muted {
                                t("未读").to_owned()
                            } else {
                                badge.clone()
                            },
                            false,
                        )
                        .absolute()
                        .right(px(-4.))
                        .top(px(-2.))
                        .bg(rgb(DANGER))
                        .rounded_full()
                        .when(item.muted, |v| v.size(px(10.)))
                        .when(!item.muted, |v| {
                            v.min_w(px(20.))
                                .h(px(20.))
                                .px(px(5.))
                                .text_center()
                                .line_height(px(19.))
                                .text_size(px(12.))
                                .text_color(rgb(PANEL))
                                .child(badge)
                        }),
                )
            });
        let heading = div()
            .flex()
            .h(px(20.))
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .text_size(px(14.))
                    .text_color(rgb(0x333333))
                    .child(title.clone()),
            )
            .child(
                div()
                    .w(px(60.))
                    .flex_shrink_0()
                    .text_right()
                    .text_size(px(12.))
                    .text_color(rgb(0x999999))
                    .child(format_time(if item.last_time > 0 {
                        item.last_time
                    } else {
                        item.updated_at
                    })),
            );
        let preview = div()
            .flex()
            .h(px(22.))
            .items_center()
            .text_color(rgb(0x999999))
            .when(
                unread && self.store.conversations.mentioned(&item.id),
                |v| {
                    v.child(
                        div()
                            .id(("conversation-mention", index))
                            .action(
                                format!("conversation-mention-{index}"),
                                t("[有人@我]"),
                                false,
                            )
                            .flex_shrink_0()
                            .text_size(px(12.))
                            .line_height(px(22.))
                            .text_color(rgb(DANGER))
                            .child(t("[有人@我]")),
                    )
                },
            )
            .when(item.outgoing_receipt, |v| {
                let read = self.store.conversations.peer_read_time(&item.id) >= item.last_time;
                v.child(
                    div()
                        .id(("conversation-receipt", index))
                        .action(
                            format!("conversation-receipt-{index}"),
                            if read { t("已读") } else { t("未读") },
                            false,
                        )
                        .flex()
                        .items_center()
                        .flex_shrink_0()
                        .w(px(17.))
                        .h(px(22.))
                        .child(receipt_icon(read)),
                )
            })
            .when(bot.is_some(), |v| {
                v.child(
                    div()
                        .flex_shrink_0()
                        .h(px(18.))
                        .line_height(px(18.))
                        .px(px(5.))
                        .mr(px(6.))
                        .rounded(px(3.))
                        .text_size(px(11.))
                        .text_color(rgb(0x337eff))
                        .bg(rgb(0xe8f2ff))
                        .child(t("子会话")),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .text_size(px(12.))
                    .line_height(px(22.))
                    .child(ui::emoji::preview(ui::i18n::preview(item))),
            )
            .child(
                div()
                    .w(px(26.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .pl(px(10.))
                    .when(item.muted, |v| {
                        v.child(electron_img("icon-xiaoximiandarao.png").size(px(14.)))
                    }),
            );
        let id = item.id.clone();
        let context = id.clone();
        div()
            .id(("conversation", index))
            .action(format!("conversation-{index}"), title.clone(), true)
            .w_full()
            .h(px(65.))
            .flex_shrink_0()
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(10.))
            .cursor_pointer()
            .bg(rgb(if selected {
                0xe4effa
            } else if item.pinned {
                0xebf3fc
            } else {
                PANEL
            }))
            .when(!selected, |v| v.hover(|s| s.bg(rgb(0xebf3fc))))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |app, event: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    app.popup(ChatPopup::Conversation(context.clone()), event.position, cx)
                }),
            )
            .on_click(cx.listener(move |app, _, _, cx| app.select_conversation(id.clone(), cx)))
            .child(image)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .child(heading)
                    .child(preview),
            )
            .into_any_element()
    }
}

pub(super) fn receipt_icon(read: bool) -> AnyElement {
    if read {
        electron_img("read.png").size(px(14.)).into_any_element()
    } else {
        div()
            .size(px(14.))
            .rounded_full()
            .border_1()
            .border_color(rgb(0x4c84ff))
            .bg(rgb(PANEL))
            .into_any_element()
    }
}

impl ImKitApp {
    pub(super) fn conversation_splitter(&self, cx: &Context<Self>) -> AnyElement {
        div()
            .id("conversation-splitter")
            .action("conversation-splitter", t("调整会话列表宽度"), true)
            .flex_shrink_0()
            .w(px(3.))
            .h_full()
            .px(px(1.))
            .bg(rgb(0xf6f8fa))
            .cursor(CursorStyle::ResizeLeftRight)
            .group("splitter")
            .child(
                div()
                    .size_full()
                    .when(self.resize_origin.is_some(), |v| v.bg(rgb(BLUE)))
                    .group_hover("splitter", |s| s.bg(rgb(BLUE))),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, e: &gpui::MouseDownEvent, _, cx| {
                    app.resize_origin = Some((e.position.x, app.conversation_width));
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .into_any_element()
    }
    pub(super) fn resize_overlay(&self, cx: &Context<Self>) -> AnyElement {
        let release =
            |app: &mut Self, _: &gpui::MouseUpEvent, _: &mut Window, cx: &mut Context<Self>| {
                app.resize_origin = None;
                cx.notify();
            };
        // Capture only inside this GPUI window. Never install a system event tap.
        div()
            .id("column-resize-overlay")
            .absolute()
            .inset_0()
            .occlude()
            .cursor(CursorStyle::ResizeLeftRight)
            .on_mouse_move(cx.listener(|a, e: &gpui::MouseMoveEvent, _, cx| {
                if e.pressed_button != Some(MouseButton::Left) {
                    a.resize_origin = None;
                } else if let Some((start, width)) = a.resize_origin {
                    a.conversation_width = (width + e.position.x - start).clamp(px(240.), px(400.));
                }
                cx.notify();
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(release))
            .into_any_element()
    }
}
