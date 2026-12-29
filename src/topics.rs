//! GPUI view of the current bot's topic list. The normal chat composer,
//! bubbles, attachment progress, menus and scroll anchors are reused.
use super::*;
use store::{FirstState, TopicStore};

#[derive(Default)]
pub(super) struct View {
    pub search: String,
    pub name: String,
    pub dialog: Option<Dialog>,
    scroll: gpui::ScrollHandle,
}
pub(super) struct Dialog {
    topic: nim::Topic,
    pub(super) delete: bool,
    busy: bool,
}

impl ImKitApp {
    pub(super) fn enter_topics(&mut self, chat: String, cx: &mut Context<Self>) {
        self.store.messages.open_topics(chat.clone());
        self.update_chat_placeholder(cx);
        self.sync_composer(cx);
        self.topic = View::default();
        self.set_text_input_value("topic-search", "", cx);
        if !self.sdk_initialized {
            return;
        }
        let mode = self.store.conversations.mode();
        self.run_request(
            cx,
            TopicStore::enter(chat.clone(), mode),
            move |app, result, _| {
                if let Ok(read) = result
                    && app.store.messages.topics.index(&chat).is_some()
                {
                    app.store.messages.topics.set_read(&chat, read);
                    app.store.conversations.mark_read(&chat);
                }
            },
        );
        self.load_topics(false, cx);
    }
    pub(super) fn load_topics(&mut self, more: bool, cx: &mut Context<Self>) {
        if !self.sdk_initialized || !self.store.messages.topic_mode() {
            return;
        }
        let Some(chat) = self.store.messages.selected().map(str::to_owned) else {
            return;
        };
        let Some(page) = self.store.messages.topics.begin(&chat, more) else {
            return;
        };
        cx.notify();
        self.run_request(
            cx,
            async move {
                let result = page.load().await.ok();
                (page, result)
            },
            |app, (page, result), cx| {
                let revision = app.store.messages.revision();
                let waiting = app
                    .store
                    .messages
                    .current_topic()
                    .is_some_and(|r| r.first().is_some());
                let summaries = app.store.messages.finish_topics(page, result);
                if waiting
                    && app
                        .store
                        .messages
                        .current_topic()
                        .is_some_and(|r| r.first().is_none())
                {
                    app.load_topic_history(cx);
                }
                if revision != app.store.messages.revision() {
                    app.close_deleted_chat(cx)
                }
                for topic in summaries {
                    app.load_topic_summary(topic, cx);
                }
            },
        );
    }
    pub(super) fn load_topic_summary(&self, topic: nim::Topic, cx: &mut Context<Self>) {
        if self
            .store
            .messages
            .topics
            .index(&topic.conversation_id)
            .and_then(|i| i.get(&topic.topic_id))
            .is_none()
        {
            return;
        }
        let Some(root) = TopicStore::summary_root(&topic) else {
            return;
        };
        if root.sender_id != self.store.account() {
            return;
        }
        self.run_request(cx, TopicStore::local_replies(root), move |app, res, _| {
            if let Ok(replies) = res {
                app.store.messages.topics.accept_summary(&topic, &replies);
            }
        });
    }
    pub(super) fn read_topic(&self, cx: &mut Context<Self>) {
        let Some(row) = self.store.messages.current_topic() else {
            return;
        };
        if row.first().is_some() || !self.window_active {
            return;
        }
        let chat = row.topic.conversation_id.clone();
        self.run_request(
            cx,
            TopicStore::mark_read(chat.clone(), self.store.conversations.mode()),
            move |app, res, _| {
                if let Ok(read) = res
                    && app.store.messages.topics.index(&chat).is_some()
                {
                    app.store.messages.topics.set_read(&chat, read);
                    app.store.conversations.mark_read(&chat);
                }
            },
        );
    }
    pub(super) fn open_topic(&mut self, id: Option<&str>, cx: &mut Context<Self>) {
        if let Some(id) = id {
            if !self.store.messages.select_topic(id) {
                return;
            }
        } else {
            if self.sdk_initialized
                && !matches!(
                    nim::Client::login_service().and_then(|s| s.get_login_status()),
                    Ok(nim::LoginStatus::LoggedIn)
                )
            {
                self.show_toast(ToastKind::Info, t("当前离线，暂无法新建会话"), cx);
                return;
            }
            self.store.messages.new_topic();
        }
        self.reset_chat_view(cx);
        self.text_inputs["message-composer"]
            .clone()
            .update(cx, |v, _| v.clear_edits());
        self.sync_composer(cx);
        self.message_scroll.scroll_to_bottom();
        self.load_topic_history(cx);
        cx.notify();
    }
    pub(super) fn load_topic_history(&mut self, cx: &mut Context<Self>) {
        if !self.sdk_initialized {
            return;
        }
        let jump = self.jump_revision;
        let Some(page) = self.store.messages.begin_topic_history() else {
            return;
        };
        cx.notify();
        self.run_request(
            cx,
            async move {
                let result = page.load().await.ok();
                (page, result)
            },
            move |app, (page, result), cx| {
                let initial = page.initial();
                let position = app.current_reading_position();
                if app.store.messages.finish_topic_history(page, result) {
                    if initial && app.jump_revision == jump {
                        app.message_scroll.scroll_to_bottom();
                        if app.page == Page::Conversations {
                            app.read_topic(cx);
                        }
                    } else if !initial && app.jump_revision == jump {
                        app.reading_position = position
                    }
                    app.load_message_interactions(cx);
                }
            },
        );
    }
    pub(super) fn open_topic_dialog(&mut self, id: &str, delete: bool, cx: &mut Context<Self>) {
        let Some(row) = self.store.messages.topic_list().and_then(|s| s.get(id)) else {
            return;
        };
        if row.first().is_some() && !delete {
            return;
        }
        let topic = row.topic.clone();
        self.set_text_input_value(
            "topic-name",
            row.title_in(self.desktop.language).to_owned(),
            cx,
        );
        self.topic.dialog = Some(Dialog {
            topic,
            delete,
            busy: false,
        });
        cx.notify();
    }
    pub(super) fn close_topic_dialog(&mut self, cx: &mut Context<Self>) {
        if self.topic.dialog.as_ref().is_some_and(|d| !d.busy) {
            self.topic.dialog = None;
            cx.notify()
        }
    }
    fn forget_topic(&mut self, t: &nim::Topic, cx: &mut Context<Self>) {
        if self
            .store
            .messages
            .remove_topic(&t.conversation_id, &t.topic_id)
        {
            self.close_deleted_chat(cx);
        }
        self.topic.dialog = None;
        cx.notify();
    }
    pub(super) fn confirm_topic(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.topic.dialog.as_mut() else {
            return;
        };
        if d.busy {
            return;
        }
        let t = d.topic.clone();
        let Some(row) = self
            .store
            .messages
            .topic_list()
            .and_then(|s| s.get(&t.topic_id))
            .filter(|r| r.topic.conversation_id == t.conversation_id)
        else {
            self.close_topic_dialog(cx);
            return;
        };
        let name = self.topic.name.trim().to_owned();
        if !d.delete && name.is_empty() {
            return;
        }
        if row.first().is_some() {
            if d.delete {
                self.forget_topic(&t, cx)
            }
            return;
        }
        d.busy = true;
        cx.notify();
        let delete = d.delete;
        let original = t.clone();
        self.run_request(
            cx,
            async move {
                if delete {
                    TopicStore::delete(t).await.map(|_| None)
                } else {
                    TopicStore::rename(t, name).await.map(Some)
                }
            },
            move |app, result, cx| {
                let Some(d) = app.topic.dialog.as_mut().filter(|d| {
                    d.topic.topic_id == original.topic_id
                        && d.topic.conversation_id == original.conversation_id
                }) else {
                    return;
                };
                d.busy = false;
                match result {
                    Ok(Some(t)) => {
                        app.store.messages.upsert_topic(t);
                        app.close_topic_dialog(cx)
                    }
                    Ok(None) => app.forget_topic(&original, cx),
                    Err(e) => app.show_toast(
                        ToastKind::Error,
                        tr_format!(
                            "{}失败（{}）",
                            "{} failed ({})",
                            if delete {
                                ui::i18n::t("删除")
                            } else {
                                ui::i18n::t("重命名")
                            },
                            e.code
                        ),
                        cx,
                    ),
                }
            },
        )
    }
    pub(super) fn render_topic_dialog(&self, cx: &Context<Self>) -> AnyElement {
        let d = self.topic.dialog.as_ref().unwrap();
        let enabled = !d.busy && (d.delete || !self.topic.name.trim().is_empty());
        ui::modal_backdrop("topic-dialog")
            .occlude()
            .on_click(cx.listener(|a, _, _, cx| a.close_topic_dialog(cx)))
            .child(
                ui::modal_panel()
                    .id("topic-dialog-body")
                    .w(px(400.))
                    .occlude()
                    .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
                    .child(div().text_size(px(16.)).child(if d.delete {
                        t("删除子会话")
                    } else {
                        t("重命名")
                    }))
                    .child(if d.delete {
                        div()
                            .text_size(px(14.))
                            .child(t("是否确认删除该子会话？"))
                            .child(
                                div()
                                    .truncate()
                                    .text_color(rgb(SUBTEXT))
                                    .child(d.topic.topic_name.clone()),
                            )
                            .into_any_element()
                    } else {
                        self.dialog_input("topic-name", cx)
                    })
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(10.))
                            .child(self.conversation_action_button(
                                "topic-cancel",
                                t("取消").into(),
                                cx,
                                Self::close_topic_dialog,
                            ))
                            .child(self.button_with_enabled(
                                "topic-confirm",
                                t("确定"),
                                enabled,
                                cx,
                                Self::confirm_topic,
                            )),
                    ),
            )
            .into_any_element()
    }
    pub(super) fn topic_blank(&self, cx: &Context<Self>) -> AnyElement {
        div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(18.))
            .items_center()
            .justify_center()
            .text_size(px(14.))
            .text_color(rgb(SUBTEXT))
            .child(t("请选择或新建一个子会话"))
            .child(self.button("topic-start", t("新建子会话"), cx, |a, cx| {
                a.open_topic(None, cx)
            }))
            .into_any_element()
    }
    pub(super) fn topic_status(&self, cx: &Context<Self>) -> AnyElement {
        let state = &self.store.messages;
        let banner = div()
            .flex_shrink_0()
            .flex()
            .justify_center()
            .items_center()
            .gap(px(8.))
            .bg(rgb(0xf6f8fa))
            .text_size(px(13.))
            .text_color(rgb(SUBTEXT));
        if let Some(r) = state.current_topic()
            && let Some(first) = r.first()
        {
            return banner
                .py(px(12.))
                .child(
                    div()
                        .max_w(gpui::relative(0.65))
                        .truncate()
                        .rounded(px(8.))
                        .p(px(10.))
                        .bg(rgb(0xd6e5f6))
                        .text_color(rgb(TEXT))
                        .child(r.summary(self.desktop.language)),
                )
                .child(match first {
                    FirstState::Sending => t("发送中…"),
                    FirstState::Failed => t("发送失败"),
                    FirstState::AwaitingTopic => t("正在同步子会话…"),
                })
                .when(first == FirstState::Failed, |v| {
                    v.child(self.conversation_action_button(
                        "topic-resend",
                        t("重发").into(),
                        cx,
                        |a, cx| a.dispatch_message(true, cx),
                    ))
                })
                .when(first == FirstState::AwaitingTopic, |v| {
                    v.child(self.conversation_action_button(
                        "topic-sync",
                        t("刷新").into(),
                        cx,
                        |a, cx| a.load_topics(false, cx),
                    ))
                })
                .into_any_element();
        }
        banner
            .when(state.topic_history_failed(), |v| {
                v.child(self.conversation_action_button(
                    "topic-history-retry",
                    t("加载失败，点击重试").into(),
                    cx,
                    Self::load_topic_history,
                ))
            })
            .when(state.topic_history_loading(), |v| v.child(t("加载中…")))
            .into_any_element()
    }
}
impl ImKitApp {
    pub(super) fn topic_column(&self, cx: &Context<Self>) -> AnyElement {
        let messages = &self.store.messages;
        let Some(index) = messages.topic_list() else {
            return div().into_any_element();
        };
        let term = self.topic.search.trim().to_ascii_lowercase();
        let matches = index
            .rows()
            .iter()
            .filter(|r| {
                r.title_in(self.desktop.language)
                    .to_ascii_lowercase()
                    .contains(&term)
            })
            .collect::<Vec<_>>();
        let (editor, focus) = self.text_input_entity("topic-search", cx).unwrap();
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .px(px(12.))
            .h(px(48.))
            .flex_shrink_0()
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(0x1f2329))
                    .child(t("小信 AI · 子会话")),
            )
            .child(
                div()
                    .id("topic-new")
                    .action("topic-new", t("新建子会话"), true)
                    .cursor_pointer()
                    .size(px(30.))
                    .rounded(px(6.))
                    .flex()
                    .justify_center()
                    .items_center()
                    .hover(|s| s.bg(rgb(0xf0f2f5)))
                    .active(|s| s.bg(rgb(0xe8ebef)))
                    .text_color(rgb(0x9aa3af))
                    .text_size(px(26.))
                    .child("+")
                    .on_click(cx.listener(|a, _, window, cx| {
                        a.open_topic(None, cx);
                        if !a.store.messages.topic_index() {
                            window.focus(&a.text_inputs["message-composer"].read(cx).focus_handle())
                        }
                    })),
            );
        let search = ui::input_shell("topic-search", &focus, false)
            .h(px(26.))
            .px(px(8.))
            .border_0()
            .rounded(px(4.))
            .bg(rgb(0xf7f8fa))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |_, _, w, _| w.focus(&focus)),
            )
            .child(electron_img("icon-sousuo.png").size(px(12.)))
            .child(editor)
            .when(!self.topic.search.is_empty(), |v| {
                v.child(
                    div()
                        .id("topic-clear")
                        .action("topic-clear", t("清空搜索"), true)
                        .cursor_pointer()
                        .text_color(rgb(SUBTEXT))
                        .child("×")
                        .on_click(cx.listener(|a, _, _, cx| {
                            a.set_text_input_value("topic-search", "", cx)
                        })),
                )
            });
        let body = ui::components::list("topic-list")
            .flex_1()
            .min_h(px(0.))
            .py(px(4.))
            .track_scroll(&self.topic.scroll)
            .on_scroll_wheel(cx.listener(|a, _, w, cx| {
                cx.defer_in(w, |a, _, cx| {
                    let scroll = &a.topic.scroll;
                    if scroll.max_offset().height + scroll.offset().y < px(50.)
                        && a.store
                            .messages
                            .topic_list()
                            .is_some_and(|s| s.more() && !s.failed())
                    {
                        a.load_topics(true, cx);
                    }
                });
                a.hovered_message = None;
            }))
            .when(
                matches.is_empty() && !index.loading() && !index.failed(),
                |v| {
                    v.child(
                        div()
                            .text_size(px(14.))
                            .text_color(rgb(0x86909c))
                            .py(px(32.))
                            .text_center()
                            .child(if term.is_empty() {
                                t("还没有会话，开始第一个吧")
                            } else {
                                t("未找到相关子会话")
                            }),
                    )
                },
            )
            .children(matches.into_iter().enumerate().map(|(i, row)| {
                let id = row.topic.topic_id.clone();
                let context_id = id.clone();
                let active = messages.topic_id() == Some(&id);
                let lower = row.title_in(self.desktop.language).to_ascii_lowercase();
                let title = gpui::StyledText::new(row.title_in(self.desktop.language).to_owned())
                    .with_highlights(
                        lower
                            .match_indices(&term)
                            .filter(|(_, s)| !s.is_empty())
                            .map(|(pos, s)| {
                                (
                                    pos..pos + s.len(),
                                    gpui::HighlightStyle {
                                        color: Some(rgb(0x337eff).into()),
                                        ..Default::default()
                                    },
                                )
                            }),
                    );
                div()
                    .id(gpui::SharedString::from(format!("topic-{id}")))
                    .action(
                        format!("topic-row-{i}"),
                        row.title_in(self.desktop.language),
                        true,
                    )
                    .w_full()
                    .h(px(58.))
                    .flex_shrink_0()
                    .flex()
                    .gap(px(8.))
                    .py(px(10.))
                    .px(px(14.))
                    .cursor_pointer()
                    .when(active, |s| s.bg(rgb(0xe8f0ff)))
                    .when(!active, |s| s.hover(|s| s.bg(rgb(0xf0f2f5))))
                    .child(
                        div()
                            .size(px(8.))
                            .flex_shrink_0()
                            .mt(px(6.))
                            .rounded_full()
                            .bg(rgb(row.color())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .line_height(px(18.))
                            .child(
                                div()
                                    .flex()
                                    .gap(px(8.))
                                    .items_center()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.))
                                            .truncate()
                                            .text_color(rgb(0x262626))
                                            .text_size(px(13.))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .child(title),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(rgb(SUBTEXT))
                                            .child(format_time(row.timestamp())),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(6.))
                                    .items_center()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.))
                                            .truncate()
                                            .text_size(px(12.))
                                            .text_color(rgb(SUBTEXT))
                                            .child(match row.first() {
                                                Some(FirstState::Failed) => {
                                                    tr_format!(
                                                        "[发送失败] {}",
                                                        "[Failed] {}",
                                                        row.summary(self.desktop.language)
                                                    )
                                                }
                                                Some(FirstState::Sending) => t("发送中…").into(),
                                                _ => row.summary(self.desktop.language),
                                            }),
                                    )
                                    .when(row.unread(index.read_time()), |v| {
                                        v.child(div().size(px(8.)).rounded_full().bg(rgb(0xf53f3f)))
                                    }),
                            ),
                    )
                    .on_click(cx.listener(move |a, _, _, cx| a.open_topic(Some(&id), cx)))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |a, e: &gpui::MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            a.popup(ChatPopup::Topic(context_id.clone()), e.position, cx)
                        }),
                    )
            }))
            .when(index.loading(), |v| {
                v.child(
                    div()
                        .py(px(10.))
                        .text_center()
                        .text_color(rgb(SUBTEXT))
                        .text_size(px(13.))
                        .child(t("加载中…")),
                )
            })
            .when(!index.loading() && (index.failed() || index.more()), |v| {
                let more = index.more();
                v.child(
                    self.conversation_action_button(
                        "topic-more",
                        if index.failed() {
                            t("加载失败，点击重试")
                        } else {
                            t("加载更多")
                        }
                        .into(),
                        cx,
                        move |a, cx| a.load_topics(more, cx),
                    ),
                )
            });
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(px(240.))
            .h_full()
            .bg(rgb(PANEL))
            .border_r_1()
            .border_color(rgb(0xebedf0))
            .child(head)
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .px(px(12.))
                    .pb(px(8.))
                    .child(search),
            )
            .child(body)
            .into_any_element()
    }
}
