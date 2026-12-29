//! Chat history drawer and navigation. Queries and page invalidation live in MessageStore.
use super::*;

impl ImKitApp {
    pub(super) fn near_latest(&self) -> bool {
        self.message_scroll.near_bottom(px(50.))
    }
    pub(super) fn read_to_latest(&mut self, cx: &mut Context<Self>) {
        self.unread_below = false;
        self.jumped = false;
        if self.sdk_initialized {
            self.mark_selected_conversation_read(cx);
            self.acknowledge_messages(cx);
        }
        cx.notify();
    }
    pub(super) fn on_incoming_message(&mut self, cx: &mut Context<Self>) {
        if self.window_active
            && self.page == Page::Conversations
            && self.near_latest()
            && !self.jumped
            && !self.store.messages.selecting()
        {
            self.message_scroll.scroll_to_bottom();
            self.read_to_latest(cx);
        } else {
            self.unread_below = true;
            cx.notify();
        }
    }

    pub(super) fn return_to_latest(&mut self, cx: &mut Context<Self>) {
        self.jump_revision += 1;
        self.highlighted = None;
        self.reading_position = None;
        self.store.messages.return_to_recent();
        if self.sdk_initialized
            && self.store.messages.rows().is_empty()
            && let Some(id) = self.store.messages.selected()
        {
            self.load_messages(id.to_owned(), cx);
        }
        self.message_scroll.scroll_to_bottom();
        self.read_to_latest(cx);
    }

    pub(super) fn return_to_latest_button(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let unread = self.unread_below;
        let (id, title) = if unread {
            ("new-messages", t("您收到了新消息"))
        } else {
            ("back-to-bottom", t("回到底部"))
        };
        let shadow = |y, blur, color| gpui::BoxShadow {
            color: rgba(color).into(),
            offset: gpui::point(px(0.), px(y)),
            blur_radius: px(blur),
            spread_radius: px(0.),
        };
        div()
            .absolute()
            .bottom(px(if unread && self.store.messages.selecting() {
                180.
            } else {
                80.
            }))
            .left_0()
            .right_0()
            .flex()
            .when(unread, |s| s.justify_center())
            .when(!unread, |s| s.justify_end().pr(px(20.)))
            .child(
                div()
                    .id(id)
                    .action(id, title, true)
                    .occlude()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .cursor_pointer()
                    .bg(rgb(PANEL))
                    .text_color(rgb(0x000000))
                    .px(px(16.))
                    .py(px(8.))
                    .rounded(px(20.))
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .shadow(vec![shadow(2., 8., 0x337eff4d)])
                    .hover(move |s| {
                        s.bg(rgb(0xebeff1))
                            .shadow(vec![shadow(4., 12., 0x337eff66)])
                    })
                    .child(title)
                    .child(electron_img("icon-down-arrow.png").size(px(16.)))
                    .on_click(cx.listener(|app, _, _, cx| app.return_to_latest(cx))),
            )
    }

    pub(super) fn load_history_page(
        &mut self,
        direction: nim::QueryDirection,
        cx: &mut Context<Self>,
    ) {
        if !self.sdk_initialized {
            return;
        }
        if self.store.messages.topic_mode() {
            if direction == nim::QueryDirection::Desc {
                self.load_topic_history(cx)
            }
            return;
        }
        let Some(request) = self.store.messages.begin_page(direction) else {
            return;
        };
        cx.notify();
        let jump = self.jump_revision;
        self.run_request(
            cx,
            async move {
                let result = request.load().await;
                (request, result)
            },
            move |app, (request, result), cx| {
                let position = app.current_reading_position();
                match app.store.messages.finish_page(request, result) {
                    Ok(true) => {
                        if app.jump_revision == jump && app.page == Page::Conversations {
                            app.reading_position = position;
                        }
                        app.load_message_interactions(cx);
                    }
                    Ok(false) => {}
                    Err(e) => app.show_toast(
                        ToastKind::Error,
                        tr_format!("加载历史消息失败：{e}", "Failed to load history: {e}"),
                        cx,
                    ),
                }
            },
        );
    }

    pub(super) fn current_reading_position(&self) -> Option<(String, ui::scroll::Placement)> {
        let (index, offset) = self.message_scroll.logical_scroll_top();
        Some((
            self.store.messages.rows().get(index)?.id.clone(),
            ui::scroll::Placement::Top(offset),
        ))
    }

    pub(super) fn close_history(&mut self, cx: &mut Context<Self>) {
        self.message_search_open = false;
        self.clear_message_search(cx);
    }

    pub(super) fn load_more_results(&mut self, cx: &mut Context<Self>) {
        let Some(request) = self.store.messages.next_search_page() else {
            return;
        };
        self.run_request(
            cx,
            async move {
                let result = request.execute().await;
                (request, result)
            },
            |app, (request, result), _| app.store.messages.finish_search(request, result),
        );
        cx.notify();
    }

    pub(super) fn jump_to_result(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(hit) = self.store.messages.search_results().get(index) else {
            return;
        };
        let message = hit.source.clone();
        let id = message.message_client_id.clone();
        let conversation = message.conversation_id.clone();
        self.close_history(cx);
        if self.store.messages.selected() != Some(&conversation) {
            self.select_conversation(conversation, cx);
        }
        if self.store.messages.topic_mode() {
            let Some(t) = message.topic_refer.as_ref() else {
                self.show_toast(ToastKind::Info, t("该消息不属于子会话"), cx);
                return;
            };
            if self
                .store
                .messages
                .topic_list()
                .and_then(|s| s.get(&t.topic_id))
                .is_some()
            {
                self.open_topic(Some(&t.topic_id), cx);
                self.store
                    .messages
                    .accept_history(self.store.messages.revision(), vec![message]);
                self.highlight_message(id, cx);
            } else if self.sdk_initialized {
                let refer = t.clone();
                let revision = self.store.messages.revision();
                self.run_request(
                    cx,
                    async move {
                        nim::Client::topic_service()?
                            .get_topic_by_refer(&refer)
                            .await
                    },
                    move |app, res, cx| {
                        if app.store.messages.revision() != revision {
                            return;
                        }
                        if let Ok(topic) = res
                            && app.store.messages.upsert_topic(topic.clone())
                        {
                            app.open_topic(Some(&topic.topic_id), cx);
                            app.store
                                .messages
                                .accept_history(app.store.messages.revision(), vec![message]);
                            app.highlight_message(id, cx);
                        } else {
                            app.show_toast(ToastKind::Info, ui::i18n::t("找不到该子会话"), cx)
                        }
                    },
                )
            }
            return;
        }
        self.jump_to_message(message, cx);
    }

    pub(super) fn jump_to_quote(&mut self, refer: nim::MessageRefer, cx: &mut Context<Self>) {
        let messages = &self.store.messages;
        if messages.selecting() || !messages.reference_available(&refer) {
            return;
        }
        if let Some(row) = messages.get(&refer.message_client_id) {
            self.jump_to_message(row.source.clone(), cx);
            return;
        }
        if !self.sdk_initialized || messages.topic_mode() {
            return;
        }
        let revision = messages.revision();
        self.jump_revision += 1;
        let jump = self.jump_revision;
        self.run_request(
            cx,
            async move {
                let result = store::MessageStore::resolve_reference(&refer).await;
                (refer, result)
            },
            move |app, (refer, result), cx| {
                let messages = &app.store.messages;
                if app.jump_revision != jump
                    || messages.revision() != revision
                    || messages.selecting()
                {
                    return;
                }
                match result {
                    Ok(Some(message)) if messages.reference_available(&refer) => {
                        app.jump_to_message(message, cx)
                    }
                    Err(e) => app.show_toast(
                        ToastKind::Error,
                        tr_format!("无法定位历史消息：{e}", "Cannot locate message: {e}"),
                        cx,
                    ),
                    _ => app.show_toast(ToastKind::Info, t("引用消息已删除或撤回"), cx),
                }
            },
        );
    }

    fn jump_to_message(&mut self, message: nim::Message, cx: &mut Context<Self>) {
        let id = message.message_client_id.clone();
        self.reading_position = None;
        self.highlighted = None;
        self.jump_revision += 1;
        let jump = self.jump_revision;
        let revision = self.store.messages.revision();
        if self.store.messages.get(&id).is_some() || !self.sdk_initialized {
            if !self.store.messages.rows().iter().any(|row| row.id == id) {
                self.store.messages.return_to_recent();
            }
            self.store.messages.accept_history(revision, vec![message]);
            self.highlight_message(id, cx);
            return;
        }
        self.run_request(
            cx,
            store::MessageStore::surrounding_history(message, self.store.settings.cloud_search()),
            move |app, result, cx| {
                if app.jump_revision != jump || revision != app.store.messages.revision() {
                    return;
                }
                match result {
                    Ok(messages) => {
                        if !app.store.messages.accept_context(revision, &id, messages) {
                            app.show_toast(ToastKind::Info, t("消息已删除或撤回"), cx);
                            return;
                        }
                        app.highlight_message(id, cx);
                        app.load_message_interactions(cx);
                    }
                    Err(e) => app.show_toast(
                        ToastKind::Error,
                        tr_format!("无法定位历史消息：{e}", "Cannot locate message: {e}"),
                        cx,
                    ),
                }
            },
        );
    }
    fn highlight_message(&mut self, id: String, cx: &mut Context<Self>) {
        if self.store.messages.get(&id).is_none_or(|m| m.recalled) {
            self.show_toast(ToastKind::Info, t("消息已删除或撤回"), cx);
            return;
        };
        let jump = self.jump_revision;
        self.reading_position = Some((id.clone(), ui::scroll::Placement::Center));
        self.highlighted = Some(id);
        self.jumped = true;
        self.run_request(
            cx,
            smol::Timer::after(Duration::from_millis(800)),
            move |app, _, _| {
                if app.jump_revision == jump {
                    app.highlighted = None;
                }
            },
        );
        cx.notify();
    }

    fn search_result(
        &self,
        index: usize,
        message: &ChatMessage,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let sender = &message.source.sender_id;
        let name = self.store.message_sender(message);
        let term = self.store.messages.search_keyword().to_ascii_lowercase();
        let preview_text = message
            .attachment
            .as_ref()
            .filter(|a| !a.name.is_empty())
            .map(|a| format!("[{}] {}", a.kind, a.name))
            .or_else(|| {
                store::MergeCard::from_message(&message.source).and_then(|c| {
                    c.abstracts
                        .first()
                        .map(|a| format!("[聊天记录] {}", a.content))
                })
            })
            .unwrap_or_else(|| message.text.clone());
        let lower = preview_text.to_ascii_lowercase();
        let hits = lower
            .match_indices(&term)
            .filter(|(_, s)| !s.is_empty())
            .map(|(start, s)| {
                (
                    start..start + s.len(),
                    gpui::HighlightStyle {
                        color: Some(rgb(0x337ecc).into()),
                        font_weight: Some(gpui::FontWeight::SEMIBOLD),
                        ..Default::default()
                    },
                )
            });
        let preview = gpui::StyledText::new(preview_text).with_highlights(hits);
        ui::components::list_item(("history-row", index), false, 80.)
            .action(format!("history-result-{index}"), t("定位消息"), true)
            .flex_shrink_0()
            .rounded(px(0.))
            .items_start()
            .px(px(12.))
            .py(px(10.))
            .gap(px(8.))
            .border_b_1()
            .border_color(rgb(0xf5f5f5))
            .child(div().mt(px(4.)).child(self.user_avatar(sender, name, 32.)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .mb(px(2.))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .child(name.clone()),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(px(11.))
                                    .text_color(rgb(0x999999))
                                    .child(format_time(message.timestamp)),
                            ),
                    )
                    .child(
                        div()
                            .line_height(px(18.2))
                            .max_h(px(36.4))
                            .overflow_hidden()
                            .child(preview),
                    ),
            )
            .on_click(cx.listener(move |app, _, _, cx| app.jump_to_result(index, cx)))
    }

    pub(super) fn history_drawer(&self, cx: &Context<Self>) -> AnyElement {
        let results = self.store.messages.search_results();
        let status = self.store.messages.search_status();
        let more = self.store.messages.has_next_page();
        let list = ui::components::list("history-results")
            .track_scroll(&self.history_scroll)
            .flex_1()
            .min_h(px(0.))
            .on_scroll_wheel(cx.listener(|_, _, window, cx| {
                cx.defer_in(window, |app, _, cx| {
                    let scroll = &app.history_scroll;
                    if app.message_search_open
                        && scroll.max_offset().height + scroll.offset().y <= px(50.)
                    {
                        app.load_more_results(cx);
                    }
                });
            }))
            .children(
                results
                    .iter()
                    .enumerate()
                    .map(|(i, m)| self.search_result(i, m, cx)),
            )
            .when(results.is_empty() || status.is_some(), |v| {
                v.child(
                    div()
                        .py(px(32.))
                        .text_center()
                        .text_color(rgb(0x999999))
                        .child(t(status.unwrap_or("输入关键字搜索历史记录")).to_owned()),
                )
            })
            .when_some(self.store.messages.search_end(), |v, label| {
                v.child(
                    div()
                        .py(px(16.))
                        .text_center()
                        .text_color(rgb(SUBTEXT))
                        .child(t(label)),
                )
            })
            .when(more, |v| {
                v.child(
                    ui::button(
                        "history-more",
                        t("加载更多"),
                        ui::ButtonVariant::Text,
                        ui::ButtonSize::Medium,
                        false,
                        false,
                    )
                    .flex_shrink_0()
                    .on_click(cx.listener(|app, _, _, cx| app.load_more_results(cx))),
                )
            });
        div()
            .id("history-mask")
            .absolute()
            .inset_0()
            .occlude()
            .on_click(cx.listener(|app, _, _, cx| app.close_history(cx)))
            .child(
                div()
                    .id("history-panel")
                    .action("history-panel", t("搜索聊天记录"), true)
                    .absolute()
                    .top(px(96.))
                    .right(px(52.))
                    .bottom_0()
                    .w(px(360.))
                    .max_w(gpui::relative(0.9))
                    .text_size(px(14.))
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
                                    .ml(px(5.))
                                    .text_size(px(16.))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .child(t("搜索聊天记录")),
                            )
                            .child(
                                ui::components::icon_button_image(
                                    "history-close",
                                    electron_image_source("icon-guanbi.png"),
                                    16.,
                                    false,
                                )
                                .action("history-close", t("关闭"), true)
                                .on_click(cx.listener(|app, _, _, cx| app.close_history(cx))),
                            ),
                    )
                    .child(
                        div()
                            .p(px(16.))
                            .pb(px(28.))
                            .flex_shrink_0()
                            .border_b_1()
                            .border_color(rgb(0xf0f0f0))
                            .child(self.message_search_input(cx)),
                    )
                    .child(list),
            )
            .into_any_element()
    }
}
