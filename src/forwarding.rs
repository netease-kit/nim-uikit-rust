use super::*;

pub(super) enum ForwardSource {
    Single(String),
    Collection(String),
    Merged(store::Selection),
    Individual(store::Selection),
}
pub(super) struct Transcript {
    title: String,
    pub(super) lines: Option<Result<Vec<store::TranscriptLine>, String>>,
}

impl ImKitApp {
    fn forward_targets(&self, tab: ForwardTab) -> Vec<ForwardTarget> {
        match tab {
            ForwardTab::Recent => self
                .store
                .conversations
                .rows()
                .iter()
                .take(100)
                .map(|conversation| ForwardTarget {
                    id: conversation.id.clone(),
                    conversation_id: conversation.id.clone(),
                    title: conversation.title.clone(),
                    subtitle: ui::i18n::preview(conversation).to_owned(),
                })
                .collect(),
            ForwardTab::Friends => self
                .store
                .directory
                .rows()
                .iter()
                .filter(|contact| {
                    contact.kind == "好友"
                        && !self.store.directory.block_list().contains(&contact.id)
                })
                .map(|contact| ForwardTarget {
                    id: contact.id.clone(),
                    conversation_id: p2p_conversation_id(self.store.account(), &contact.id),
                    title: contact.title.clone(),
                    subtitle: ui::i18n::contact_subtitle(contact),
                })
                .collect(),
            ForwardTab::Teams => self
                .store
                .directory
                .rows()
                .iter()
                .filter(|contact| contact.kind == "群组")
                .map(|contact| ForwardTarget {
                    id: contact.id.clone(),
                    conversation_id: contact.conversation_id(self.store.account()),
                    title: contact.title.clone(),
                    subtitle: ui::i18n::contact_subtitle(contact),
                })
                .collect(),
        }
    }

    fn filtered_forward_targets(&self) -> Vec<ForwardTarget> {
        let query = self.forward_search.trim().to_lowercase();
        self.forward_targets(self.forward_tab)
            .into_iter()
            .filter(|target| {
                query.is_empty()
                    || target.title.to_lowercase().contains(&query)
                    || target.id.to_lowercase().contains(&query)
                    || target.subtitle.to_lowercase().contains(&query)
            })
            .collect()
    }

    pub(super) fn begin_forward(&mut self, source: ForwardSource, cx: &mut Context<Self>) {
        self.forward_source = Some(source);
        self.forward_tab = ForwardTab::Recent;
        self.forward_selected.clear();
        self.set_text_input_value("forward-search-input", "", cx);
        self.set_text_input_value("forward-comment-input", "", cx);
        cx.notify();
    }
    pub(super) fn forward_message(&mut self, id: String, cx: &mut Context<Self>) {
        if self.store.messages.get(&id).is_some_and(|m| !m.recalled) {
            self.begin_forward(ForwardSource::Single(id), cx);
        }
    }
    pub(super) fn close_forward_modal(&mut self, cx: &mut Context<Self>) {
        if self.forward_busy {
            return;
        }
        self.forward_source = None;
        self.forward_selected.clear();
        self.set_text_input_value("forward-search-input", "", cx);
        self.set_text_input_value("forward-comment-input", "", cx);
        cx.notify();
    }
    fn forward_request(&self) -> Result<store::ForwardRequest, String> {
        match self.forward_source.as_ref().ok_or(t("请先选择消息"))? {
            ForwardSource::Collection(id) => self
                .store
                .collections
                .forward(id)
                .ok_or_else(|| t("收藏已删除或消息无法转发").to_owned()),
            ForwardSource::Single(id) => self
                .store
                .messages
                .get(id)
                .filter(|m| !m.recalled)
                .map(|m| store::ForwardRequest::Single(Box::new(m.source.clone())))
                .ok_or_else(|| t("消息已删除或撤回").into()),
            ForwardSource::Individual(selection) => self.store.individual_forward(selection),
            ForwardSource::Merged(selection) => self.store.merged_forward(selection),
        }
    }
    fn send_forward_message(&mut self, cx: &mut Context<Self>) {
        if self.forward_busy {
            return;
        }
        if self.forward_selected.is_empty() {
            return;
        };
        let request = match self.forward_request() {
            Ok(r) => r,
            Err(e) => {
                self.show_toast(ToastKind::Error, e, cx);
                return;
            }
        };
        let comment = self.forward_comment.trim().to_string();
        self.forward_busy = true;
        self.run_request(
            cx,
            request.send(
                self.forward_selected
                    .iter()
                    .map(|t| t.conversation_id.clone())
                    .collect(),
                comment,
            ),
            move |app, result, cx| {
                app.forward_busy = false;
                match result {
                    Ok(sent) => {
                        let here = sent
                            .sent
                            .iter()
                            .any(|m| app.store.messages.selected() == Some(&m.conversation_id));
                        let any = !sent.sent.is_empty();
                        app.store.messages.apply_messages(sent.sent);
                        if here {
                            app.message_scroll.scroll_to_bottom();
                        }
                        let failures = sent
                            .failures
                            .iter()
                            .map(|(id, n, err)| {
                                let name = app
                                    .forward_selected
                                    .iter()
                                    .find(|t| &t.conversation_id == id)
                                    .map(|t| &t.title)
                                    .unwrap_or(id);
                                tr_format!(
                                    "{name}（成功 {n} 条）：{err}",
                                    "{name} ({n} sent): {err}"
                                )
                            })
                            .collect::<Vec<_>>();
                        if any {
                            if matches!(
                                app.forward_source,
                                Some(ForwardSource::Merged(_) | ForwardSource::Individual(_))
                            ) {
                                app.store.messages.end_selection();
                            }
                            app.close_forward_modal(cx);
                        }
                        if failures.is_empty() {
                            app.show_toast(ToastKind::Success, t("转发成功"), cx);
                        } else {
                            let e = failures.join("、");
                            app.show_toast(
                                ToastKind::Error,
                                tr_format!("转发失败：{e}", "Forward failed: {e}"),
                                cx,
                            );
                        }
                    }
                    Err(e) => app.show_toast(
                        ToastKind::Error,
                        tr_format!("转发失败：{e}", "Forward failed: {e}"),
                        cx,
                    ),
                }
            },
        );
        cx.notify();
    }
    pub(super) fn delete_selection(&mut self, selection: store::Selection, cx: &mut Context<Self>) {
        let messages = match selection.deletion(&self.store.messages) {
            Ok(m) => m,
            Err(e) => {
                self.show_toast(ToastKind::Error, e, cx);
                return;
            }
        };
        self.run_request(
            cx,
            store::Selection::delete(messages),
            move |app, result, cx| match result {
                Ok(()) => {
                    selection.complete_deletion(&mut app.store.messages);
                    app.sync_composer(cx);
                    app.show_toast(ToastKind::Success, t("删除成功"), cx);
                }
                Err(e) => app.show_toast(
                    ToastKind::Error,
                    tr_format!("删除失败：{e}", "Delete failed: {e}"),
                    cx,
                ),
            },
        );
    }
    fn batch_action(&mut self, key: &str, cx: &mut Context<Self>) {
        if key != "multi-delete" {
            let individual = key == "multi-individual";
            match self.store.forward_selection(individual) {
                Ok(s) => self.begin_forward(
                    if individual {
                        ForwardSource::Individual(s)
                    } else {
                        ForwardSource::Merged(s)
                    },
                    cx,
                ),
                Err(e) => self.show_toast(ToastKind::Error, t(&e).to_owned(), cx),
            }
            return;
        }
        let Ok(selected) = self.store.messages.selection() else {
            self.show_toast(ToastKind::Info, t("请选择消息"), cx);
            return;
        };
        if selected.len() > 50 {
            self.show_toast(ToastKind::Error, t("批量删除限制50条消息"), cx);
        } else {
            self.request_confirm(ConfirmAction::DeleteSelection(selected), cx);
        }
    }
    pub(super) fn multi_toolbar(&self, cx: &Context<Self>) -> AnyElement {
        div()
            .h(px(160.))
            .flex_shrink_0()
            .bg(rgb(0xf6f8fa))
            .border_t_1()
            .border_color(rgb(0xe6e6e6))
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(40.))
            .children(
                [
                    ("multi-individual", t("逐条转发"), "icon-zhuanfa.png", true),
                    ("multi-forward", t("合并转发"), "icon-zhuanfa.png", true),
                    ("multi-delete", t("删除"), "icon-delete.png", false),
                ]
                .map(|(key, label, icon, forward)| {
                    div()
                        .id(key)
                        .action(key, label, true)
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(4.))
                        .text_size(px(12.))
                        .text_color(rgb(0x666666))
                        .cursor_pointer()
                        .child(
                            ui::components::icon_button_image(
                                if !forward {
                                    "delete-icon"
                                } else if key == "multi-individual" {
                                    "individual-icon"
                                } else {
                                    "merge-icon"
                                },
                                electron_image_source(icon),
                                20.,
                                false,
                            )
                            .size(px(40.))
                            .bg(rgb(PANEL))
                            .rounded(px(8.))
                            .shadow_sm(),
                        )
                        .child(label)
                        .on_click(cx.listener(move |app, _, _, cx| app.batch_action(key, cx)))
                }),
            )
            .child(
                ui::components::icon_button_image(
                    "multi-close",
                    electron_image_source("icon-guanbi.png"),
                    16.,
                    false,
                )
                .action("multi-close", t("取消多选"), true)
                .size(px(40.))
                .absolute()
                .right_0()
                .top_0()
                .on_click(cx.listener(|app, _, _, cx| {
                    app.store.messages.end_selection();
                    cx.notify();
                })),
            )
            .into_any_element()
    }
    fn forward_field(&self, search: bool, cx: &Context<Self>) -> AnyElement {
        let id = if search {
            "forward-search-input"
        } else {
            "forward-comment-input"
        };
        let (editor, focus) = self.text_input_entity(id, cx).unwrap();
        ui::input_shell(id, &focus, self.forward_busy)
            .h(px(32.))
            .rounded(px(4.))
            .px(px(11.))
            .gap(px(6.))
            .border_color(rgb(0xd9d9d9))
            .bg(rgb(PANEL))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |app, _, window, _| {
                    if !app.forward_busy {
                        window.focus(&focus)
                    }
                }),
            )
            .when(search, |v| {
                v.child(electron_img("icon-sousuo.png").size(px(14.)))
            })
            .child(editor)
            .when(search && !self.forward_search.is_empty(), |field| {
                field.child(
                    ui::components::icon_button("clear-forward", "×", false)
                        .action("clear-forward", t("清空搜索"), true)
                        .size(px(18.))
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.set_text_input_value("forward-search-input", "", cx)
                        })),
                )
            })
            .into_any_element()
    }
    pub(super) fn render_forward_modal(&self, cx: &Context<Self>) -> AnyElement {
        let targets = self.filtered_forward_targets();
        let selected = &self.forward_selected;
        let list = ui::components::list("forward-target-list")
            .flex_1()
            .min_h(px(0.))
            .when(targets.is_empty(), |v| {
                v.child(
                    div()
                        .pt(px(40.))
                        .text_center()
                        .text_color(rgb(SUBTEXT))
                        .child(t("暂无搜索结果")),
                )
            })
            .children(targets.into_iter().enumerate().map(|(index, target)| {
                let active = selected
                    .iter()
                    .any(|t| t.conversation_id == target.conversation_id);
                ui::components::list_item(("forward-target", index), active, 48.)
                    .action(
                        format!("forward-target-{index}"),
                        target.title.clone(),
                        !self.forward_busy,
                    )
                    .flex_shrink_0()
                    .px(px(12.))
                    .gap(px(12.))
                    .rounded(px(4.))
                    .text_size(px(14.))
                    .border_1()
                    .border_color(if active { rgb(0x1890ff) } else { rgba(0) })
                    .child(self.conversation_avatar(&target.conversation_id, &target.title, 32.))
                    .child(div().flex_1().truncate().child(target.title.clone()))
                    .on_click(cx.listener(move |app, _, _, cx| {
                        if !app.forward_busy {
                            if let Some(i) = app
                                .forward_selected
                                .iter()
                                .position(|t| t.conversation_id == target.conversation_id)
                            {
                                app.forward_selected.remove(i);
                            } else {
                                app.forward_selected.push(target.clone());
                            }
                            cx.notify();
                        }
                    }))
            }));
        let tabs = div()
            .flex()
            .flex_shrink_0()
            .px(px(16.))
            .mb(px(16.))
            .border_b_1()
            .border_color(rgb(0xf0f0f0))
            .children(
                [
                    ("forward-recent", t("最近会话"), ForwardTab::Recent),
                    ("forward-friends", t("我的好友"), ForwardTab::Friends),
                    ("forward-teams", t("我的群聊"), ForwardTab::Teams),
                ]
                .map(|(key, label, tab)| {
                    ui::components::tab(key, label, tab == self.forward_tab, self.forward_busy)
                        .action(key, label, !self.forward_busy)
                        .flex_1()
                        .h(px(50.))
                        .text_size(px(14.))
                        .on_click(cx.listener(move |app, _, _, cx| {
                            if !app.forward_busy {
                                app.forward_tab = tab;
                                cx.notify();
                            }
                        }))
                }),
            );
        ui::modal_backdrop("forward-modal-overlay")
            .occlude()
            .on_click(cx.listener(|app, _, _, cx| app.close_forward_modal(cx)))
            .child(
                ui::modal_panel()
                    .id("forward-modal-panel")
                    .w(px(900.))
                    .h(px(670.))
                    .max_h(gpui::relative(0.96))
                    .max_w(gpui::relative(0.96))
                    .p(px(24.))
                    .gap(px(0.))
                    .rounded(px(8.))
                    .text_size(px(14.))
                    .text_color(rgb(0x333333))
                    .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .mb(px(20.))
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .child(t("发送给")),
                            )
                            .child(
                                ui::components::icon_button_image(
                                    "close-forward-modal",
                                    electron_image_source("icon-guanbi.png"),
                                    16.,
                                    false,
                                )
                                .action("close-forward-modal", t("关闭"), !self.forward_busy)
                                .on_click(cx.listener(|app, _, _, cx| app.close_forward_modal(cx))),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .h(px(455.))
                            .min_h(px(0.))
                            .rounded(px(4.))
                            .border_1()
                            .border_color(rgb(0xe0e0e0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .p(px(12.))
                                    .flex()
                                    .flex_col()
                                    .border_r_1()
                                    .border_color(rgb(0xf0f0f0))
                                    .child(self.forward_field(true, cx))
                                    .child(tabs)
                                    .child(list),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .p(px(16.))
                                    .child(
                                        div()
                                            .mb(px(12.))
                                            .text_color(rgb(0x666666))
                                            .child(t("发送给")),
                                    )
                                    .child(div().flex().flex_wrap().gap(px(6.)).children(
                                        selected.iter().take(6).map(|t| {
                                            self.conversation_avatar(
                                                &t.conversation_id,
                                                &t.title,
                                                32.,
                                            )
                                        }),
                                    ))
                                    .child(
                                        div()
                                            .mt(px(10.))
                                            .text_size(px(13.))
                                            .text_color(rgb(SUBTEXT))
                                            .child(
                                                selected
                                                    .iter()
                                                    .take(6)
                                                    .map(|t| t.title.as_str())
                                                    .collect::<Vec<_>>()
                                                    .join("、"),
                                            ),
                                    )
                                    .when(selected.len() > 6, |v| {
                                        v.child(format!("+{}", selected.len() - 6))
                                    })
                                    .child(
                                        ui::components::list("chosen-targets")
                                            .mt(px(12.))
                                            .max_h(px(220.))
                                            .children(selected.iter().enumerate().map(
                                                |(i, target)| {
                                                    ui::components::list_item(
                                                        ("unselect-target", i),
                                                        false,
                                                        32.,
                                                    )
                                                    .action(
                                                        format!("unselect-target-{i}"),
                                                        target.title.clone(),
                                                        !self.forward_busy,
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .truncate()
                                                            .child(target.title.clone()),
                                                    )
                                                    .child("×")
                                                    .on_click(cx.listener(move |app, _, _, cx| {
                                                        if !app.forward_busy
                                                            && i < app.forward_selected.len()
                                                        {
                                                            app.forward_selected.remove(i);
                                                            cx.notify();
                                                        }
                                                    }))
                                                },
                                            )),
                                    ),
                            ),
                    )
                    .child(div().mt(px(12.)).child(self.forward_field(false, cx)))
                    .child(div().flex_1().min_h(px(14.)))
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(12.))
                            .child(
                                ui::button(
                                    "forward-cancel",
                                    t("取消"),
                                    ui::ButtonVariant::Default,
                                    ui::ButtonSize::Medium,
                                    self.forward_busy,
                                    false,
                                )
                                .on_click(cx.listener(|app, _, _, cx| app.close_forward_modal(cx))),
                            )
                            .child(
                                ui::button(
                                    "forward-confirm",
                                    t("发送"),
                                    ui::ButtonVariant::Primary,
                                    ui::ButtonSize::Medium,
                                    selected.is_empty() || self.forward_busy,
                                    self.forward_busy,
                                )
                                .on_click(
                                    cx.listener(|app, _, _, cx| app.send_forward_message(cx)),
                                ),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn open_transcript(&mut self, card: store::MergeCard, cx: &mut Context<Self>) {
        if self.transcripts.len() >= 3 {
            self.show_toast(ToastKind::Info, t("聊天记录最多展开3层"), cx);
            return;
        }
        self.stop_playback();
        self.transcript_revision += 1;
        let revision = self.transcript_revision;
        self.transcripts.push(Transcript {
            title: card.title(),
            lines: None,
        });
        self.run_request(
            cx,
            smol::unblock(move || card.download()),
            move |app, result, _| {
                if app.transcript_revision == revision
                    && let Some(record) = app.transcripts.last_mut()
                {
                    record.lines = Some(result);
                }
            },
        );
        cx.notify();
    }
    pub(super) fn close_transcript(&mut self, cx: &mut Context<Self>) {
        self.stop_playback();
        self.transcript_revision += 1;
        self.transcripts.pop();
        cx.notify();
    }
    pub(super) fn render_merge_card(
        &self,
        card: store::MergeCard,
        index: usize,
        cx: &Context<Self>,
    ) -> AnyElement {
        let enabled = self.page == Page::Collections
            || !self.store.messages.selecting()
            || !self.transcripts.is_empty();
        div()
            .id(("merge-card", index))
            .action(format!("merge-card-{index}"), t("聊天记录"), enabled)
            .w(px(260.))
            .max_w_full()
            .bg(rgb(PANEL))
            .p(px(12.))
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(0xdee0e2))
            .text_size(px(14.))
            .text_color(rgb(0x333333))
            .child(
                div()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .mb(px(8.))
                    .truncate()
                    .child(card.title()),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(0x666666))
                    .line_height(px(19.2))
                    .max_h(px(57.6))
                    .overflow_hidden()
                    .children(
                        card.abstracts
                            .iter()
                            .map(|a| div().child(format!("{}: {}", a.sender_nick, a.content))),
                    ),
            )
            .child(
                div()
                    .mt(px(8.))
                    .border_t_1()
                    .border_color(rgb(0xf0f0f0))
                    .pt(px(8.))
                    .text_color(rgb(0x999999))
                    .text_size(px(12.))
                    .child(t("聊天记录")),
            )
            .when(enabled, |v| {
                v.cursor_pointer()
                    .on_click(cx.listener(move |app, _, _, cx| {
                        cx.stop_propagation();
                        app.open_transcript(card.clone(), cx);
                    }))
            })
            .into_any_element()
    }
    pub(super) fn render_transcript(&self, record: &Transcript, cx: &Context<Self>) -> AnyElement {
        let content = ui::components::list("transcript-records")
            .p(px(20.))
            .flex_1()
            .min_h(px(0.))
            .gap(px(20.));
        let content = match &record.lines {
            None => content.child(t("正在加载…")),
            Some(Err(err)) => content.child(
                div()
                    .text_center()
                    .text_color(rgb(SUBTEXT))
                    .child(err.clone()),
            ),
            Some(Ok(lines)) => content.children(lines.iter().enumerate().map(|(i, line)| {
                div()
                    .flex()
                    .flex_shrink_0()
                    .gap(px(12.))
                    .child(avatar(&line.sender, &line.name, Some(&line.avatar), 36.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(
                                div()
                                    .flex()
                                    .gap(px(8.))
                                    .mb(px(6.))
                                    .text_size(px(12.))
                                    .text_color(rgb(SUBTEXT))
                                    .child(div().flex_1().truncate().child(line.name.clone()))
                                    .child(model::message_time(line.time)),
                            )
                            .child(if let Some(card) = &line.nested {
                                self.render_merge_card(card.clone(), i, cx)
                            } else if let Some(media) = &line.attachment {
                                let key = format!("transcript-{}-{i}", self.transcript_revision);
                                self.embedded_media("transcript-media", i, key, media, cx)
                            } else {
                                ui::emoji::message(&line.text)
                            }),
                    )
            })),
        };
        ui::modal_backdrop("transcript-overlay")
            .occlude()
            .on_click(cx.listener(|app, _, _, cx| app.close_transcript(cx)))
            .child(
                ui::modal_panel()
                    .id("transcript-panel")
                    .w(px(800.))
                    .h(px(680.))
                    .max_h(gpui::relative(0.96))
                    .max_w(gpui::relative(0.96))
                    .text_size(px(14.))
                    .text_color(rgb(TEXT))
                    .rounded(px(8.))
                    .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .text_size(px(16.))
                                    .child(record.title.clone()),
                            )
                            .child(
                                ui::components::icon_button_image(
                                    "transcript-close",
                                    electron_image_source("icon-guanbi.png"),
                                    16.,
                                    false,
                                )
                                .action("transcript-close", t("关闭"), true)
                                .on_click(cx.listener(|app, _, _, cx| app.close_transcript(cx))),
                            ),
                    )
                    .child(content),
            )
            .into_any_element()
    }
}
