use super::*;
mod team_notice;

#[derive(Clone)]
pub enum ChatPopup {
    Message(String),
    Collection(String),
    Reaction(String),
    Receipt(String),
    Conversation(String),
    Topic(String),
    Emoji,
    Media,
}

impl ImKitApp {
    pub(super) fn user_avatar(
        &self,
        id: &str,
        fallback: &str,
        size: f32,
    ) -> impl IntoElement + use<> {
        if let Some(bot) = self.store.robots.get(id) {
            return avatar(id, &bot.name, bot.avatar.as_deref(), size);
        }
        let contact = self.store.directory.friend(id);
        let (name, url) = if id == self.store.account() {
            (
                self.store.settings.profile().name.as_str(),
                self.store.settings.avatar(),
            )
        } else {
            (
                contact
                    .and_then(|c| c.nickname.as_deref())
                    .unwrap_or(fallback),
                contact.and_then(|c| c.avatar.as_deref()),
            )
        };
        avatar(id, name, url, size)
    }
    pub(super) fn conversation_avatar(
        &self,
        id: &str,
        fallback: &str,
        size: f32,
    ) -> impl IntoElement + use<> {
        if let Some(bot) = self.store.robots.for_chat(id) {
            return avatar(&bot.id, &bot.name, bot.avatar.as_deref(), size);
        }
        let target = parse_conversation_id(id).map(|(_, id)| id).unwrap_or(id);
        let contact = self
            .store
            .directory
            .rows()
            .iter()
            .find(|c| c.id == target && c.conversation_id(self.store.account()) == id);
        let name = contact
            .and_then(|c| c.nickname.as_deref())
            .unwrap_or(fallback);
        let url = contact.and_then(|c| c.avatar.as_deref()).or_else(|| {
            self.store
                .conversations
                .get(id)
                .and_then(|c| c.avatar.as_deref())
        });
        avatar(target, name, url, size)
    }

    pub(super) fn popup(
        &mut self,
        kind: ChatPopup,
        position: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.hovered_message = None;
        self.chat_popup = Some((kind, position));
        cx.notify();
    }

    pub(super) fn render_chat_popup(&self, cx: &Context<Self>) -> AnyElement {
        let Some((kind, position)) = &self.chat_popup else {
            return div().into_any_element();
        };
        let mut menu = ui::components::menu("chat-menu")
            .w(px(if ui::i18n::english() { 220. } else { 174. }))
            .occlude()
            .on_mouse_down_out(cx.listener(|app, _, _, cx| {
                app.chat_popup = None;
                cx.notify();
            }));
        match kind {
            ChatPopup::Message(id) => {
                let Some(m) = self.store.messages.rows().iter().find(|m| m.id == *id) else {
                    return div().into_any_element();
                };
                let favorite = self.store.collections.by_message(m).is_some();
                let pinned = m.pinned;
                let liked = m
                    .quick_comments
                    .contains(&(self.store.account().to_owned(), ui::emoji::LIKE.into()));
                let options = [
                    ("msg-copy", t("复制"), m.kind == "文本" && !m.recalled),
                    ("msg-reply", t("回复"), !m.recalled),
                    (
                        "msg-forward",
                        t("转发"),
                        !m.recalled && m.source.message_type != nim::MessageType::Audio,
                    ),
                    ("msg-multi", t("多选"), m.selectable()),
                    (
                        "msg-download",
                        t("下载"),
                        m.attachment.is_some() && !m.recalled,
                    ),
                    (
                        "msg-favorite",
                        if favorite {
                            t("取消收藏")
                        } else {
                            t("收藏")
                        },
                        !m.recalled,
                    ),
                    (
                        "msg-pin",
                        if m.pinned {
                            t("取消标记")
                        } else {
                            t("标记")
                        },
                        !m.recalled,
                    ),
                    (
                        "msg-reaction",
                        if liked {
                            t("取消点赞")
                        } else {
                            t("点赞")
                        },
                        !m.recalled,
                    ),
                    ("msg-read", t("发送已读回执"), !m.is_self && !m.recalled),
                    (
                        "msg-edit",
                        t("编辑"),
                        m.is_self && !m.recalled && m.kind == "文本",
                    ),
                    ("msg-revoke", t("撤回"), m.is_self && !m.recalled),
                    ("msg-delete", t("删除"), true),
                ];
                for (key, label, visible) in options {
                    if !visible
                        || self.store.messages.cancelled_file(&m.id) && key != "msg-delete"
                        || (m.send_failure().is_some()
                            || m.source.sending_state == Some(nim::MessageSendingState::Sending))
                            && !matches!(key, "msg-multi" | "msg-delete")
                        || self.store.messages.retry_pending(&m.id)
                        || (m.source.message_type == nim::MessageType::Call
                            && !matches!(key, "msg-multi" | "msg-delete"))
                    {
                        continue;
                    }
                    let id = id.clone();
                    menu = menu.child(self.menu_action_item(
                        key,
                        label.to_owned(),
                        cx,
                        move |app, cx| {
                            let id = id.clone();
                            match key {
                                "msg-download" => app.download_attachment(id, cx),
                                "msg-copy" => {
                                    if let Some(m) =
                                        app.store.messages.rows().iter().find(|m| m.id == id)
                                    {
                                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                            m.text.clone(),
                                        ))
                                    }
                                }
                                "msg-reply" => app.reply_to_message(id, cx),
                                "msg-forward" => app.forward_message(id, cx),
                                "msg-multi" => app.store.messages.begin_selection(&id),
                                "msg-favorite" => app.toggle_favorite_message(id, cx),
                                "msg-pin" => app.apply_message_action(
                                    id,
                                    store::MessageAction::Pin(!pinned),
                                    cx,
                                ),
                                "msg-reaction" => app.react(id, ui::emoji::LIKE, cx),
                                "msg-read" => {
                                    app.apply_message_action(id, store::MessageAction::Read, cx)
                                }
                                "msg-edit" => app.edit_message(id, cx),
                                "msg-revoke" => {
                                    app.apply_message_action(id, store::MessageAction::Revoke, cx)
                                }
                                "msg-delete" => {
                                    app.apply_message_action(id, store::MessageAction::Delete, cx)
                                }
                                _ => {}
                            }
                        },
                    ));
                }
            }
            ChatPopup::Collection(id) => {
                let Some(row) = self.store.collections.get(id) else {
                    return div().into_any_element();
                };
                menu = menu.w(px(98.)).py(px(4.)).rounded(px(6.));
                for (key, label, icon) in [
                    ("collection-forward", t("转发"), "icon-zhuanfa.png"),
                    ("collection-delete", t("删除"), "icon-delete.png"),
                ] {
                    if key == "collection-forward" && !row.can_forward() {
                        continue;
                    }
                    let id = id.clone();
                    menu = menu.child(
                        div()
                            .id(key)
                            .action(key, label, true)
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .p(px(8.))
                            .rounded(px(4.))
                            .text_size(px(14.))
                            .cursor_pointer()
                            .hover(|v| v.bg(rgb(0xf0f0f0)))
                            .child(electron_img(icon).size(px(16.)))
                            .child(label)
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.chat_popup = None;
                                if key == "collection-forward" {
                                    app.begin_forward(ForwardSource::Collection(id.clone()), cx);
                                } else {
                                    app.request_confirm(
                                        ConfirmAction::DeleteCollection(id.clone()),
                                        cx,
                                    );
                                }
                            })),
                    );
                }
            }
            ChatPopup::Conversation(id) => {
                let Some(row) = self.store.conversations.rows().iter().find(|c| c.id == *id) else {
                    return div().into_any_element();
                };
                for (key, label) in [
                    (
                        "conversation-pin",
                        if row.pinned {
                            t("取消置顶")
                        } else {
                            t("置顶")
                        },
                    ),
                    (
                        "conversation-mute",
                        if row.muted {
                            t("取消免打扰")
                        } else {
                            t("免打扰")
                        },
                    ),
                    ("conversation-read", t("标为已读")),
                    (
                        "conversation-groups",
                        if self.group_controls_open {
                            t("收起分组")
                        } else {
                            t("会话分组")
                        },
                    ),
                    ("conversation-delete", t("删除会话")),
                ] {
                    let id = id.clone();
                    menu = menu.child(self.menu_action_item(
                        key,
                        label.to_owned(),
                        cx,
                        move |app, cx| match key {
                            "conversation-pin" => app.toggle_conversation_pin(id.clone(), cx),
                            "conversation-mute" => app.toggle_conversation_mute(id.clone(), cx),
                            "conversation-read" => app.mark_conversation_read(id.clone(), cx),
                            "conversation-groups" => {
                                if app.store.conversations.mode() == sdk::ConversationMode::Cloud {
                                    app.group_controls_open = !app.group_controls_open;
                                } else {
                                    app.show_toast(
                                        ToastKind::Info,
                                        t("会话分组需要在设置中开启云端会话并重新登录"),
                                        cx,
                                    );
                                }
                            }
                            "conversation-delete" => {
                                app.request_confirm(
                                    ConfirmAction::DeleteConversation(id.clone()),
                                    cx,
                                )
                            }
                            _ => {}
                        },
                    ));
                }
                if self.store.conversations.selected_group().is_some()
                    && self.store.messages.selected() == Some(id)
                {
                    menu = menu
                        .child(self.menu_action_item(
                            "conversation-group-add",
                            t("加入分组").into(),
                            cx,
                            |app, cx| app.change_group_membership(true, cx),
                        ))
                        .child(self.menu_action_item(
                            "conversation-group-remove",
                            t("移出分组").into(),
                            cx,
                            |app, cx| app.change_group_membership(false, cx),
                        ));
                }
            }
            ChatPopup::Receipt(id) => {
                menu = menu
                    .w_auto()
                    .min_w(px(100.))
                    .max_w(px(315.))
                    .p(px(5.))
                    .child(self.receipt_panel(id, cx));
            }
            ChatPopup::Topic(id) => {
                let Some(row) = self.store.messages.topic_list().and_then(|s| s.get(id)) else {
                    return div().into_any_element();
                };
                menu = menu.w(px(132.));
                if row.first().is_none() {
                    let rename = id.clone();
                    menu = menu.child(self.menu_action_item(
                        "topic-rename",
                        t("重命名").into(),
                        cx,
                        move |a, cx| a.open_topic_dialog(&rename, false, cx),
                    ));
                }
                let remove = id.clone();
                menu = menu.child(self.menu_action_item(
                    "topic-delete",
                    t("删除").into(),
                    cx,
                    move |a, cx| a.open_topic_dialog(&remove, true, cx),
                ));
            }
            ChatPopup::Media => {
                for (id, label, kind) in [
                    ("pick-image", t("图片"), "image"),
                    ("pick-video", t("视频"), "video"),
                    ("pick-audio", t("音频"), "audio"),
                ] {
                    menu =
                        menu.child(self.menu_action_item(id, label.into(), cx, move |app, cx| {
                            app.choose_attachment(kind, cx)
                        }));
                }
            }
            ChatPopup::Emoji | ChatPopup::Reaction(_) => {
                let message = if let ChatPopup::Reaction(id) = kind {
                    Some(id.as_str())
                } else {
                    None
                };
                menu = menu
                    .w(px(410.))
                    .h(px(320.))
                    .p(px(10.))
                    .rounded(px(6.))
                    .child(self.face_picker(message, cx));
            }
        }
        gpui::anchored()
            .position(*position)
            .snap_to_window()
            .child(menu)
            .into_any_element()
    }

    pub(super) fn stranger_tip(&self, name: &str, cx: &Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(8.))
            .px(px(12.))
            .py(px(8.))
            .mb(px(12.))
            .rounded(px(6.))
            .bg(rgb(0xfffbe6))
            .child(electron_img("icon-warning.png").size(px(16.)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .text_color(rgb(0))
                    .child(tr_format!(
                        "{name} 当前不是您的好友，请注意保护个人隐私安全",
                        "{name} is not your friend. Protect your personal information."
                    )),
            )
            .child(
                div()
                    .id("stranger-close")
                    .action("stranger-close", t("关闭非好友提示"), true)
                    .rounded(px(2.))
                    .p(px(2.))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgba(0xd46b081a)))
                    .child(electron_img("icon-guanbi.png").size(px(14.)))
                    .on_click(cx.listener(|a, _, _, cx| {
                        a.stranger_dismissed = true;
                        cx.notify()
                    })),
            )
            .into_any_element()
    }

    pub(super) fn chat_header(&self, title: String, cx: &Context<Self>) -> AnyElement {
        let id = self
            .store
            .messages
            .selected()
            .map(str::to_owned)
            .unwrap_or_default();
        let contact = self
            .store
            .directory
            .rows()
            .iter()
            .find(|c| c.conversation_id(self.store.account()) == id);
        if self.store.messages.topic_mode() {
            let label = self
                .store
                .messages
                .current_topic()
                .map_or(t("新会话"), |r| r.title_in(self.desktop.language))
                .to_owned();
            return div()
                .h(px(60.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(12.))
                .bg(rgb(0xf6f8fa))
                .border_b_1()
                .border_color(rgb(BORDER))
                .child(self.header_avatar(&id, &title, cx))
                .child(div().flex_1().truncate().text_size(px(16.)).child(label))
                .into_any_element();
        }
        let name = contact.map(|c| c.title.as_str()).unwrap_or(&title);
        let subtitle = contact
            .and_then(|c| c.team.as_ref())
            .map(|t| tr_format!("({}人)", "({})", t.member_count))
            .or_else(|| self.peer_status(&id).map(|(_, label)| label.into()));
        div()
            .h(px(60.))
            .flex_shrink_0()
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(10.))
            .bg(rgb(0xF6F8FA))
            .border_b_1()
            .border_color(rgb(0xdbe0e8))
            .child(self.header_avatar(&id, name, cx))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .items_center()
                    .text_size(px(16.))
                    .child(
                        div()
                            .min_w(px(0.))
                            .truncate()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(rgb(0x000000))
                            .id("chat-title")
                            .when_some(
                                parse_conversation_id(&id).filter(|(kind, peer)| {
                                    *kind == nim::ConversationType::P2P
                                        && *peer != self.store.account()
                                }),
                                |v, (_, peer)| {
                                    let peer = peer.to_owned();
                                    v.action("chat-title", t("查看名片"), true)
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |app, _, _, cx| {
                                            app.open_card(peer.clone(), cx)
                                        }))
                                },
                            )
                            .child(name.to_owned()),
                    )
                    .when_some(subtitle, |v, label| {
                        v.child(div().flex_shrink_0().text_color(rgb(0x999999)).child(label))
                    }),
            )
            .child(
                ui::components::icon_button_image(
                    "chat-history",
                    electron_image_source("icon-chat-history.png"),
                    24.,
                    false,
                )
                .action("chat-history", t("聊天记录"), true)
                .on_click(cx.listener(|app, _, _, cx| {
                    app.clear_message_search(cx);
                    app.message_search_open = true;
                    cx.notify();
                })),
            )
            .child(
                ui::components::icon_button_image(
                    "chat-settings",
                    electron_image_source("setting.png"),
                    24.,
                    false,
                )
                .action("chat-settings", t("会话设置"), true)
                .on_click(cx.listener(move |app, _, _, cx| app.open_settings_drawer(&id, cx))),
            )
            .into_any_element()
    }

    pub(super) fn composer(&self, cx: &Context<Self>) -> AnyElement {
        let (editor, focus) = self.text_input_entity("message-composer", cx).unwrap();
        let state = &self.store.messages;
        let enabled = state.can_send();
        let label = ui::i18n::composer(state.composer_label());
        let icon = |id: &'static str, label: &'static str, asset: &'static str, enabled: bool| {
            ui::components::icon_button_image(id, electron_image_source(asset), 20., false)
                .action(id, label, enabled)
                .w(px(30.))
                .h(px(45.))
                .when(!enabled, |btn| btn.cursor_default())
        };
        div()
            .relative()
            .p(px(16.))
            .flex_shrink_0()
            .bg(rgb(PANEL))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .border_1()
                    .border_color(rgb(0xdde0e5))
                    .rounded(px(4.))
                    .on_drop(cx.listener(Self::drop_files))
                    .drag_over::<gpui::ExternalPaths>(|s, _, _, _| {
                        s.border_color(rgb(BLUE)).bg(rgb(HEADER))
                    })
                    .when(state.picking(), |panel| {
                        panel.child(
                            div()
                                .px(px(12.))
                                .text_size(px(13.))
                                .text_color(rgb(SUBTEXT))
                                .child(t("正在准备附件…")),
                        )
                    })
                    .when_some(state.picked_filename(), |panel, name| {
                        panel.child(
                            div()
                                .id("pending-file")
                                .action("pending-file", name, true)
                                .flex()
                                .items_center()
                                .px(px(12.))
                                .h(px(36.))
                                .gap(px(8.))
                                .bg(rgb(0xf7f7f7))
                                .when_some(state.picked_image(), |v, path| {
                                    v.child(
                                        img(path.to_path_buf())
                                            .size(px(30.))
                                            .object_fit(ObjectFit::Contain),
                                    )
                                })
                                .when(state.picked_image().is_none(), |v| {
                                    v.child(electron_img(ui::media::file_icon(name)).size(px(18.)))
                                })
                                .child(div().flex_1().truncate().text_size(px(13.)).child(
                                    tr_format!("待发送附件 · {name}", "Attachment · {name}"),
                                ))
                                .child(
                                    ui::components::icon_button("remove-file", "×", false)
                                        .action("remove-file", t("移除附件"), true)
                                        .on_click(cx.listener(|app, _, _, cx| {
                                            app.store.messages.unpick_attachment();
                                            cx.notify();
                                        })),
                                ),
                        )
                    })
                    .when_some(state.upload_percent(), |panel, percent| {
                        let cancelling = state.cancelling_upload();
                        let label = if cancelling {
                            t("取消中…").to_owned()
                        } else if percent == 100 {
                            t("发送中…").to_owned()
                        } else {
                            tr_format!(
                                "上传中 {percent}%  {}",
                                "Uploading {percent}%  {}",
                                state.upload_speed().unwrap_or_default()
                            )
                        };
                        panel.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .px(px(12.))
                                .h(px(30.))
                                .bg(rgb(0xf6f8fa))
                                .child(
                                    div()
                                        .flex_1()
                                        .h(px(4.))
                                        .rounded_full()
                                        .overflow_hidden()
                                        .bg(rgb(0xe6e9ee))
                                        .child(
                                            div()
                                                .h_full()
                                                .w(gpui::relative(percent as f32 / 100.))
                                                .bg(rgb(BLUE)),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(rgb(SUBTEXT))
                                        .child(label),
                                )
                                .when(percent < 100 && !cancelling, |row| {
                                    row.child(
                                        ui::components::icon_button_image(
                                            "cancel-upload",
                                            electron_image_source("icon-guanbi.png"),
                                            14.,
                                            false,
                                        )
                                        .action("cancel-upload", t("取消上传"), true)
                                        .on_click(
                                            cx.listener(|app, _, _, cx| app.cancel_upload(cx)),
                                        ),
                                    )
                                }),
                        )
                    })
                    .when(!label.is_empty(), |panel| {
                        panel.child(
                            div()
                                .bg(rgb(0xf7f7f7))
                                .px(px(12.))
                                .h(px(30.))
                                .mx(px(12.))
                                .mt(px(12.))
                                .mb(px(8.))
                                .rounded(px(4.))
                                .flex()
                                .items_center()
                                .child(
                                    div()
                                        .flex_1()
                                        .truncate()
                                        .text_size(px(13.))
                                        .text_color(rgb(SUBTEXT))
                                        .child(label.to_owned()),
                                )
                                .child(
                                    ui::components::icon_button("cancel-reply", "×", false)
                                        .action("cancel-reply", t("取消"), true)
                                        .on_click(cx.listener(|app, _, _, cx| {
                                            app.cancel_reply(cx);
                                        })),
                                ),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .px(px(10.))
                            .gap(px(4.))
                            .child(
                                ui::textarea_shell("message-composer", &focus, false)
                                    .min_h(px(36.))
                                    .max_h(px(96.))
                                    .min_w(px(0.))
                                    .py(px(8.))
                                    .pl(px(2.))
                                    .pr(px(12.))
                                    .border_0()
                                    .bg(rgb(PANEL))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |_, _, window, _| window.focus(&focus)),
                                    )
                                    .when(self.mention_picker.is_some(), |v| {
                                        v.capture_action(cx.listener(
                                            |app, _: &ui::text_input::Up, _, cx| {
                                                app.step_mention(-1, cx)
                                            },
                                        ))
                                        .capture_action(
                                            cx.listener(|app, _: &ui::text_input::Down, _, cx| {
                                                app.step_mention(1, cx)
                                            }),
                                        )
                                    })
                                    .capture_action(cx.listener(Self::delete_mention))
                                    .capture_action(cx.listener(Self::paste_composer))
                                    .on_key_down(cx.listener(Self::handle_composer_submit_key))
                                    .child(editor),
                            )
                            .child(
                                icon("emoji-picker", t("表情"), "icon-biaoqing.png", true)
                                    .on_click(cx.listener(|app, e: &gpui::ClickEvent, _, cx| {
                                        app.popup(ChatPopup::Emoji, e.position(), cx)
                                    })),
                            )
                            .child(
                                icon("pick-media", t("图片和视频"), "icon-tupian.png", true)
                                    .on_click(cx.listener(|app, e: &gpui::ClickEvent, _, cx| {
                                        app.popup(ChatPopup::Media, e.position(), cx)
                                    })),
                            )
                            .child(icon("pick-file", t("文件"), "file.png", true).on_click(
                                cx.listener(|app, _, _, cx| app.choose_attachment("file", cx)),
                            ))
                            .child(
                                icon(
                                    "send",
                                    t("发送"),
                                    if enabled {
                                        "icon-send-selected.png"
                                    } else {
                                        "sending.png"
                                    },
                                    enabled,
                                )
                                .on_click(cx.listener(
                                    move |app, _, _, cx| {
                                        if enabled {
                                            app.send_message(cx)
                                        }
                                    },
                                )),
                            ),
                    ),
            )
            .when(self.mention_picker.is_some(), |v| {
                v.child(self.mention_menu(cx))
            })
            .into_any_element()
    }

    pub(super) fn chat_messages(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let rows = self.store.messages.rows();
        let target = self.reading_position.as_ref().and_then(|(id, placement)| {
            self.store
                .messages
                .visible_index(id)
                .map(|index| (index, *placement))
        });
        let messages = self.message_scroll.rows(
            self.store.messages.revision(),
            rows.len(),
            target,
            cx.processor(|app, index, _, cx| app.message_row(index, cx)),
        );
        div()
            .id("message-list-scroll")
            .min_h(px(0.))
            .relative()
            .overflow_hidden()
            .on_mouse_move(cx.listener(|app, _, _, cx| {
                if app.hovered_message.take().is_some() {
                    cx.notify();
                }
            }))
            .on_hover(cx.listener(|app, inside: &bool, _, cx| {
                if !inside && app.hovered_message.take().is_some() {
                    cx.notify();
                }
            }))
            .on_scroll_wheel(
                cx.listener(|app, event: &gpui::ScrollWheelEvent, window, cx| {
                    app.hovered_message = None;
                    let delta = event.delta.pixel_delta(px(22.)).y;
                    let revision = app.store.messages.revision();
                    cx.defer_in(window, move |app, _, cx| {
                        if revision != app.store.messages.revision()
                            || app.page != Page::Conversations
                        {
                            return;
                        }
                        if delta > px(0.) && app.message_scroll.near_top(px(50.)) {
                            app.load_history_page(nim::QueryDirection::Desc, cx);
                        } else if delta < px(0.) && app.near_latest() {
                            if app.store.messages.has_newer() {
                                app.load_history_page(nim::QueryDirection::Asc, cx);
                            } else if app.unread_below || app.jumped {
                                app.read_to_latest(cx);
                            }
                        }
                    });
                }),
            )
            .flex_1()
            .bg(rgb(0xf6f8fa))
            .when(rows.is_empty(), |v| {
                v.pl(px(10.)).pr(px(15.)).pt(px(30.)).pb(px(10.))
            })
            .when(
                rows.is_empty()
                    && self
                        .store
                        .messages
                        .current_topic()
                        .is_none_or(|r| r.first().is_none())
                    && !self.store.messages.topic_history_loading()
                    && !self.store.messages.topic_history_failed(),
                |list| {
                    list.child(
                        div()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(rgb(SUBTEXT))
                            .child(t("暂无消息，发送第一条消息吧")),
                    )
                },
            )
            .when(!rows.is_empty(), |v| v.child(messages))
    }

    fn failure_button(
        &self,
        m: &ChatMessage,
        i: usize,
        reason: &str,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = m.id.clone();
        let enabled = !self.store.messages.selecting() && m.retryable();
        let label = t(reason).to_owned();
        div()
            .id(("retry-message", i))
            .action(format!("retry-message-{i}"), label.clone(), enabled)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(px(24.))
            .mb(px(10.))
            .mr(px(4.))
            .tooltip(move |_, cx| cx.new(|_| ui::components::Tooltip(label.clone())).into())
            .when(enabled, |d| {
                d.cursor_pointer()
                    .hover(|s| s.opacity(0.8))
                    .on_click(cx.listener(move |app, _, _, cx| {
                        cx.stop_propagation();
                        app.retry_failed(&id, cx);
                    }))
            })
            .child(
                div()
                    .size(px(16.))
                    .rounded_full()
                    .bg(rgb(0xf24957))
                    .text_center()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(rgb(0xffffff))
                    .child("!"),
            )
    }

    fn message_row(&self, i: usize, cx: &Context<Self>) -> AnyElement {
        let rows = self.store.messages.rows();
        let m = &rows[i];
        let id = m.id.clone();
        let self_sent = m.is_self;
        let selecting = self.store.messages.selecting();
        let selectable = selecting && m.selectable();
        let checked = self.store.messages.checked(&id);
        let can_hover =
            !selecting && self.chat_popup.is_none() && m.selectable() && m.send_failure().is_none();
        let hover = can_hover && self.hovered_message.as_ref() == Some(&id);
        let merge = store::MergeCard::from_message(&m.source);
        let quote = m.source.thread_reply.as_ref();
        let name = self.store.message_sender(m);
        let retry_pending = self.store.messages.retry_pending(&m.id);
        let failure = m.send_failure().filter(|_| {
            !self.store.messages.cancelled_file(&m.id)
                && !retry_pending
                && !self.store.messages.topic_mode()
        });
        let text = div()
            .id(("bubble", i))
            .action(format!("bubble-{i}"), t("消息"), true)
            .max_w(px(600.))
            .py(px(12.))
            .px(px(16.))
            .text_size(px(14.))
            .line_height(px(22.))
            .text_color(rgb(0x000000))
            .bg(rgb(if self_sent { 0xd6e5f6 } else { 0xe8eaed }))
            .rounded(px(8.))
            .when(self_sent, |s| s.rounded_tr(px(0.)))
            .when(!self_sent, |s| s.rounded_tl(px(0.)))
            .when(
                merge.is_some()
                    || m.attachment
                        .as_ref()
                        .is_some_and(|a| matches!(a.kind.as_str(), "图片" | "视频" | "文件")),
                |s| s.p(px(0.)).bg(rgba(0)),
            )
            .when(can_hover, |s| {
                let message = id.clone();
                s.on_mouse_move(cx.listener(move |app, _, _, cx| {
                    cx.stop_propagation();
                    if app.hovered_message.as_ref() != Some(&message) {
                        app.hovered_message = Some(message.clone());
                        cx.notify();
                    }
                }))
            })
            .when(!selecting, |s| {
                s.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |app, e: &gpui::MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        app.popup(ChatPopup::Message(id.clone()), e.position, cx);
                    }),
                )
            })
            .when_some(quote, |bubble, refer| {
                let available = self.store.messages.reference_available(refer);
                let parent = self.store.messages.get(&refer.message_client_id);
                let enabled = available
                    && !selecting
                    && (parent.is_some()
                        || (self.sdk_initialized && !self.store.messages.topic_mode()));
                let caption = if !available {
                    t("引用消息已删除或撤回").to_owned()
                } else if let Some(q) = parent {
                    format!("{}：{}", self.store.message_sender(q), q.text)
                } else {
                    t("查看引用消息").to_owned()
                };
                bubble.child(
                    div()
                        .id(("quote", i))
                        .action(format!("quote-{i}"), caption.clone(), enabled)
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .text_color(rgb(0x687386))
                        .truncate()
                        .max_w(px(480.))
                        .border_l_2()
                        .border_color(rgb(0xb5bdca))
                        .pl(px(6.))
                        .mb(px(4.))
                        .when(enabled, |q| {
                            let refer = refer.clone();
                            q.cursor_pointer()
                                .hover(|s| s.text_color(rgb(BLUE)))
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    cx.stop_propagation();
                                    app.jump_to_quote(refer.clone(), cx);
                                }))
                        })
                        .child(caption),
                )
            })
            .when(merge.is_none() && m.attachment.is_none(), |s| {
                let bot = self
                    .store
                    .robots
                    .for_chat(&m.source.conversation_id)
                    .map(|r| r.id.as_str());
                if !m.recalled && ui::markdown::eligible(&m.source, bot) {
                    s.child(ui::markdown::render(&m.text, !selecting))
                } else {
                    s.child(mentions::rich_text(m, !selecting))
                }
            })
            .when(m.attachment.is_some(), |s| {
                s.child(self.render_attachment_card(m, i, cx))
            })
            .when_some(merge, |s, card| {
                s.child(self.render_merge_card(card, i, cx))
            })
            .when(!m.quick_comments.is_empty(), |s| {
                s.child(self.reaction_row(m, i, cx))
            })
            .when(hover, |s| s.child(self.hover_actions(m, cx)));
        let row = div()
            .id(("select-row", i))
            .pt(px(8.))
            .px(px(10.))
            .pb(px(10.))
            .when(m.pinned && !m.recalled, |v| v.bg(rgb(0xfffbea)))
            .when(self.highlighted.as_ref() == Some(&m.id), |v| {
                v.bg(rgba(0xffd7004d))
                    .rounded(px(8.))
                    .shadow(vec![gpui::BoxShadow {
                        color: rgba(0xffd70066).into(),
                        offset: Default::default(),
                        blur_radius: px(15.),
                        spread_radius: px(0.),
                    }])
            })
            .flex_shrink_0()
            .when(selectable, |s| {
                let message = m.id.clone();
                s.cursor_pointer()
                    .rounded(px(6.))
                    .hover(|r| r.bg(rgb(0xf0f5ff)))
                    .when(checked, |r| r.bg(rgb(0xe6f2ff)))
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.store.messages.toggle_selected(&message);
                        cx.notify();
                    }))
            })
            .flex()
            .flex_col()
            .when_some(
                self.store.messages.earlier_status().filter(|_| i == 0),
                |row, status| {
                    row.child(
                        div()
                            .absolute()
                            .top(px(-20.))
                            .left_0()
                            .right_0()
                            .text_center()
                            .text_size(px(14.))
                            .text_color(rgb(0xb3b7bc))
                            .child(t(status)),
                    )
                },
            )
            .when(m.recalled || m.kind == "通知", |row| {
                row.child(
                    div()
                        .text_center()
                        .text_color(rgb(SUBTEXT))
                        .text_size(px(12.))
                        .child(if m.recalled {
                            if selecting {
                                t("此消息已撤回").to_owned()
                            } else if self_sent {
                                t("你撤回了一条消息").to_owned()
                            } else {
                                tr_format!("{name} 撤回了一条消息", "{name} recalled a message")
                            }
                        } else if let Some(text) = self.team_notice(m) {
                            text
                        } else if m.source.text.is_empty() {
                            t(&m.text).to_owned()
                        } else {
                            m.text.clone()
                        })
                        .when(!selecting && self.store.messages.can_reedit(&m.id), |v| {
                            let id = m.id.clone();
                            v.child(
                                div()
                                    .id(("reedit", i))
                                    .action(format!("reedit-{i}"), t("重新编辑"), true)
                                    .ml(px(8.))
                                    .text_color(rgb(0x337eff))
                                    .cursor_pointer()
                                    .child(t("重新编辑"))
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        if app.store.messages.reedit_recalled(&id) {
                                            app.sync_composer(cx);
                                            window.focus(
                                                &app.text_inputs["message-composer"]
                                                    .read(cx)
                                                    .focus_handle(),
                                            );
                                            cx.notify();
                                        } else {
                                            app.show_toast(
                                                ToastKind::Info,
                                                t("请先处理当前草稿或检查撤回时间"),
                                                cx,
                                            );
                                        }
                                    })),
                            )
                        })
                        .flex()
                        .justify_center(),
                )
            })
            .when(!m.recalled && m.kind != "通知", |row| {
                row.child(
                    div()
                        .flex()
                        .gap(px(10.))
                        .when(selectable, |row| {
                            row.child(
                                ui::components::checkbox(("msg-check", i), "", checked, false)
                                    .action(format!("select-message-{i}"), t("选择消息"), true),
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .min_w(px(0.))
                                .items_start()
                                .gap(px(8.))
                                .when(self_sent, |row| row.flex_row_reverse())
                                .child({
                                    let sender = m.source.sender_id.clone();
                                    div()
                                        .id(("message-avatar", i))
                                        .action(
                                            format!("message-avatar-{i}"),
                                            t("查看名片"),
                                            !self_sent && !selecting,
                                        )
                                        .child(self.user_avatar(&sender, name, 32.))
                                        .when(!self_sent && !selecting, |v| {
                                            v.cursor_pointer().on_click(cx.listener(
                                                move |app, _, _, cx| {
                                                    cx.stop_propagation();
                                                    app.open_card(sender.clone(), cx);
                                                },
                                            ))
                                        })
                                })
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .min_w(px(0.))
                                        .max_w(gpui::relative(0.75))
                                        .gap(px(4.))
                                        .when(self_sent, |s| s.items_end())
                                        .when(!self_sent, |s| s.items_start())
                                        .child(
                                            div()
                                                .max_w(px(300.))
                                                .truncate()
                                                .text_size(px(12.))
                                                .h(px(20.))
                                                .line_height(px(20.))
                                                .text_color(rgb(0x999999))
                                                .child(name.clone()),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_end()
                                                .max_w_full()
                                                .when_some(failure, |v, reason| {
                                                    v.child(self.failure_button(m, i, reason, cx))
                                                })
                                                .when(m.shows_receipt(), |v| {
                                                    v.child(self.receipt_button(m, i, cx))
                                                })
                                                .child(text),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(6.))
                                                .text_size(px(11.))
                                                .line_height(px(16.))
                                                .text_color(rgb(0x999999))
                                                .when(
                                                    failure.is_none()
                                                        && (retry_pending
                                                            || matches!(
                                                        m.source.sending_state,
                                                        Some(
                                                            nim::MessageSendingState::Sending
                                                                | nim::MessageSendingState::Failed
                                                        )
                                                    )),
                                                    |s| {
                                                        s.child(
                                                            t(if retry_pending {
                                                                "发送中…"
                                                            } else {
                                                                &m.sending_state
                                                            })
                                                            .to_owned(),
                                                        )
                                                    },
                                                )
                                                .when(
                                                    self.store.messages.cancelled_file(&m.id)
                                                        && !selecting,
                                                    |s| {
                                                        let key = m.id.clone();
                                                        s.child(
                                                            ui::components::inline_action(
                                                                ("retry-upload", i),
                                                                t("重新上传"),
                                                                true,
                                                                false,
                                                            )
                                                            .action(
                                                                format!("retry-upload-{i}"),
                                                                t("重新上传"),
                                                                true,
                                                            )
                                                            .on_click(cx.listener(
                                                                move |app, _, _, cx| {
                                                                    if app
                                                                        .store
                                                                        .messages
                                                                        .restore_upload(&key)
                                                                    {
                                                                        app.sync_composer(cx);
                                                                        cx.notify();
                                                                    } else {
                                                                        app.show_toast(
                                                                            ToastKind::Info,
                                                                            t("请先处理当前草稿"),
                                                                            cx,
                                                                        );
                                                                    }
                                                                },
                                                            )),
                                                        )
                                                    },
                                                )
                                                .child(model::message_time(m.timestamp)),
                                        ),
                                ),
                        ),
                )
            });
        div()
            .w_full()
            .pl(px(10.))
            .pr(px(15.))
            .when(i == 0, |v| v.pt(ui::scroll::TOP_INSET))
            .when(i + 1 == rows.len(), |v| v.pb(px(10.)))
            .child(row)
            .into_any_element()
    }
}
