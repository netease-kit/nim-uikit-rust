use super::*;
use store::TurnState;

impl ImKitApp {
    pub(super) fn keep_turns(&mut self, id: &str, on: bool, cx: &mut Context<Self>) {
        if self.store.ai.set_keep(id, on).is_err() {
            self.show_toast(ToastKind::Error, t("本机记录设置失败"), cx)
        } else {
            self.show_toast(
                ToastKind::Success,
                if on {
                    t("问答将保存在本机")
                } else {
                    t("已删除该数字人的本机记录")
                },
                cx,
            )
        }
    }

    fn send_ai_prompt(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.store.directory.selected().map(str::to_owned) else {
            return;
        };
        if !self
            .store
            .directory
            .rows()
            .iter()
            .any(|c| c.id == id && c.kind == "机器人")
        {
            return;
        }
        let Some(request) = self.store.ai.begin(&id) else {
            return;
        };
        self.set_text_input_value("ai-prompt", "", cx);
        self.bot_scroll.scroll_to_bottom();
        let weak = self.session_handle(cx);
        let bot = id.clone();
        let task = cx.spawn(async move |_, cx| {
            let result = async {
                let mut stream = request.stream().await?;
                loop {
                    let next =
                        futures_util::future::select(Box::pin(request.stopped()), stream.next())
                            .await;
                    let chunk = match next {
                        futures_util::future::Either::Left(_) => {
                            stream.stop().await?;
                            return nim::Result::Ok(TurnState::Stopped);
                        }
                        futures_util::future::Either::Right((Some(chunk), _)) => chunk?,
                        futures_util::future::Either::Right((None, _)) => break,
                    };
                    if let Some(content) = chunk.content {
                        weak.update(cx, |app, cx| {
                            app.store.ai.update(&id, content.msg);
                            if app.store.directory.selected() == Some(&id)
                                && app.bot_scroll.max_offset().height + app.bot_scroll.offset().y
                                    < px(60.)
                            {
                                app.bot_scroll.scroll_to_bottom();
                            }
                            cx.notify();
                        });
                    }
                }
                if let Some(reply) = stream.final_result() {
                    if let Some(content) = &reply.content
                        && !content.msg.is_empty()
                    {
                        weak.update(cx, |app, _| app.store.ai.update(&id, content.msg.clone()));
                    }
                    if reply.ai_stream_status == nim::AIModelStreamCallStatus::Stopped {
                        return Ok(TurnState::Stopped);
                    }
                }
                Ok(TurnState::Complete)
            }
            .await;
            weak.update(cx, |app, cx| {
                app.store
                    .ai
                    .finish(&id, result.as_ref().copied().unwrap_or(TurnState::Failed));
                if app.store.ai.save_turns(&id).is_err() {
                    app.show_toast(ToastKind::Error, t("本次问答未能保存到本机"), cx);
                }
                if let Err(e) = result
                    && app.store.directory.selected() == Some(&id)
                {
                    app.show_toast(
                        ToastKind::Error,
                        tr_format!("AI 调用失败：{e}", "AI request failed: {e}"),
                        cx,
                    );
                }
                cx.notify();
            });
        });
        self.ai_tasks.insert(bot, task);
        cx.notify();
    }

    pub(super) fn bot_chat(&self, contact: &ContactRow, cx: &Context<Self>) -> AnyElement {
        let id = &contact.id;
        let ai = &self.store.ai;
        let busy = ai.busy(id);
        let history = ui::components::list("bot-history")
            .track_scroll(&self.bot_scroll)
            .flex_1()
            .min_h(px(0.))
            .p(px(20.))
            .gap(px(14.))
            .when(ai.history(id).is_empty(), |list| {
                list.child(
                    div()
                        .text_center()
                        .text_color(rgb(SUBTEXT))
                        .child(ui::i18n::contact_subtitle(contact)),
                )
            })
            .children(ai.history(id).iter().enumerate().map(|(index, turn)| {
                let state = match turn.state {
                    TurnState::Streaming => Some(t("正在回复…")),
                    TurnState::Stopped => Some(t("已停止生成")),
                    TurnState::Failed => Some(t("回复失败")),
                    TurnState::Complete => None,
                };
                div()
                    .id(("bot-turn", index))
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(
                        div()
                            .flex()
                            .flex_row_reverse()
                            .gap(px(10.))
                            .child(self.user_avatar(
                                self.store.account(),
                                self.store.account(),
                                36.,
                            ))
                            .child(
                                div()
                                    .max_w(gpui::relative(0.75))
                                    .px(px(12.))
                                    .py(px(9.))
                                    .bg(rgb(0xd6e5f6))
                                    .rounded(px(8.))
                                    .rounded_tr(px(0.))
                                    .child(turn.prompt.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(10.))
                            .child(avatar(id, &contact.title, contact.avatar.as_deref(), 36.))
                            .child(
                                div()
                                    .max_w(gpui::relative(0.75))
                                    .px(px(12.))
                                    .py(px(9.))
                                    .bg(rgb(0xe8eaed))
                                    .rounded(px(8.))
                                    .rounded_tl(px(0.))
                                    .when(!turn.answer.is_empty(), |v| {
                                        v.child(ui::markdown::render(&turn.answer, true))
                                    })
                                    .when_some(state, |v, label| {
                                        v.child(
                                            div()
                                                .text_size(px(12.))
                                                .text_color(rgb(SUBTEXT))
                                                .child(label),
                                        )
                                    }),
                            ),
                    )
            }));
        let (editor, focus) = self.text_input_entity("ai-prompt", cx).unwrap();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .h_full()
            .min_w(px(0.))
            .text_color(rgb(TEXT))
            .text_size(px(14.))
            .line_height(px(22.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .flex_shrink_0()
                    .h(px(60.))
                    .px(px(12.))
                    .bg(rgb(0xf6f8fa))
                    .child(avatar(id, &contact.title, contact.avatar.as_deref(), 36.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_size(px(16.))
                            .truncate()
                            .child(contact.title.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(SUBTEXT))
                            .child(t("保留本机记录")),
                    )
                    .child({
                        let on = ai.keeping(id);
                        let available = ai.can_keep(id);
                        let bot = id.clone();
                        ui::components::switch("ai-archive", on, !available)
                            .action("ai-archive", t("保留本机记录"), available)
                            .when(available, |v| {
                                v.on_click(cx.listener(move |a, _, _, cx| {
                                    if on {
                                        a.request_confirm(
                                            ConfirmAction::RemoveAiArchive(bot.clone()),
                                            cx,
                                        )
                                    } else {
                                        a.keep_turns(&bot, true, cx)
                                    }
                                }))
                            })
                    }),
            )
            .child(history)
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(10.))
                    .p(px(16.))
                    .bg(rgb(PANEL))
                    .child(
                        ui::textarea_shell("ai-prompt", &focus, false)
                            .h(px(68.))
                            .bg(rgb(PANEL))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |_, _, window, _| window.focus(&focus)),
                            )
                            .on_key_down(cx.listener(|app, e: &KeyDownEvent, _, cx| {
                                if e.keystroke.key == "enter"
                                    && !e.keystroke.modifiers.shift
                                    && !app.text_inputs["ai-prompt"].read(cx).is_composing()
                                {
                                    cx.stop_propagation();
                                    app.send_ai_prompt(cx);
                                }
                            }))
                            .child(editor),
                    )
                    .child(if busy {
                        let id = id.clone();
                        ui::button(
                            "stop-ai",
                            t("停止生成"),
                            ui::ButtonVariant::Default,
                            ui::ButtonSize::Medium,
                            false,
                            false,
                        )
                        .on_click(cx.listener(move |app, _, _, _| app.store.ai.stop(&id)))
                        .into_any_element()
                    } else {
                        self.button_with_enabled(
                            "send-ai-prompt",
                            t("发送"),
                            !ai.draft(id).trim().is_empty(),
                            cx,
                            Self::send_ai_prompt,
                        )
                        .into_any_element()
                    }),
            )
            .into_any_element()
    }
}
