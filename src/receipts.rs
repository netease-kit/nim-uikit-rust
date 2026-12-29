use super::*;

fn sector(read: u32, unread: u32) -> AnyElement {
    if read == 0 || unread == 0 {
        return conversation_list::receipt_icon(read > 0);
    }
    let sweep = std::f32::consts::TAU * read as f32 / (read as f32 + unread as f32);
    div()
        .relative()
        .size(px(14.))
        .rounded_full()
        .border_1()
        .border_color(rgb(0x4c84ff))
        .bg(rgb(0xeeeeee))
        .child(
            gpui::canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let mut path = gpui::PathBuilder::fill();
                    let center = bounds.center();
                    path.move_to(center);
                    for i in 0..=32 {
                        let angle = sweep * i as f32 / 32.;
                        path.line_to(
                            center + gpui::point(px(6.5 * angle.sin()), px(-6.5 * angle.cos())),
                        );
                    }
                    path.close();
                    if let Ok(path) = path.build() {
                        window.paint_path(path, rgb(0x4c84ff));
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
        .into_any_element()
}

impl ImKitApp {
    pub(super) fn acknowledge_messages(&mut self, cx: &mut Context<Self>) {
        if !self.sdk_initialized
            || !self.window_active
            || self.page != Page::Conversations
            || self.jumped
            || self.unread_below
            || self.store.messages.selecting()
        {
            return;
        }
        #[cfg(not(test))]
        let batches = self.store.messages.begin_read_receipts();
        #[cfg(test)]
        let batches = {
            // Allow real receipt delivery only for the exact opt-in test message.
            let Some((chat, sender, text)) = &self.receipt_fixture else {
                return;
            };
            self.store.messages.begin_filtered_receipts(|m| {
                m.conversation_id == *chat && m.sender_id == *sender && m.text == *text
            })
        };
        for batch in batches {
            self.run_request(
                cx,
                async move {
                    let ok = batch.send().await.is_ok();
                    (batch, ok)
                },
                |app, (batch, ok), _| app.store.messages.finish_read_receipts(batch, ok),
            );
        }
    }
    pub(super) fn receipt_button(
        &self,
        m: &ChatMessage,
        index: usize,
        cx: &Context<Self>,
    ) -> AnyElement {
        let team = m.source.conversation_type == nim::ConversationType::Team;
        let interactive = team
            && !self.store.messages.selecting()
            && m.team_receipt
                .as_ref()
                .is_some_and(|r| r.read_count > 0 && r.unread_count > 0);
        let (icon, label) = if team {
            let (read, unread) = m
                .team_receipt
                .as_ref()
                .map(|r| (r.read_count, r.unread_count))
                .unwrap_or_default();
            (
                sector(read, unread),
                if read == 0 && unread == 0 {
                    t("查看已读详情").to_owned()
                } else {
                    tr_format!(
                        "已读{read}人，未读{unread}人",
                        "Read: {read}, unread: {unread}"
                    )
                },
            )
        } else {
            (
                conversation_list::receipt_icon(m.peer_read),
                if m.peer_read {
                    t("已读")
                } else {
                    t("未读")
                }
                .into(),
            )
        };
        let id = m.id.clone();
        div()
            .id(("message-receipt", index))
            .action(format!("message-receipt-{index}"), label, interactive)
            .flex()
            .items_center()
            .justify_center()
            .w(px(24.))
            .h(px(20.))
            .flex_shrink_0()
            .child(icon)
            .when(interactive, |v| {
                v.cursor_pointer()
                    .on_click(cx.listener(move |app, e: &gpui::ClickEvent, _, cx| {
                        cx.stop_propagation();
                        app.popup(ChatPopup::Receipt(id.clone()), e.position(), cx);
                        app.load_receipt(&id, cx);
                    }))
            })
            .into_any_element()
    }
    pub(super) fn load_receipt(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(request) = self.store.messages.begin_receipt_detail(id) else {
            return;
        };
        if self.sdk_initialized {
            self.run_request(
                cx,
                async move {
                    let result = request.load().await.ok();
                    (request, result)
                },
                |app, (request, result), _| {
                    app.store.messages.finish_receipt_detail(request, result)
                },
            );
        }
        cx.notify()
    }
    pub(super) fn receipt_panel(&self, id: &str, cx: &Context<Self>) -> AnyElement {
        use store::ReceiptState;
        let text = |label: &'static str| {
            div()
                .py(px(6.))
                .px(px(10.))
                .text_size(px(14.))
                .text_color(rgb(0x333333))
                .child(label)
                .into_any_element()
        };
        let Some(state) = self.store.messages.receipt_detail(id) else {
            return text(t("消息已失效"));
        };
        let detail = match state {
            ReceiptState::Loading => return text(t("加载中…")),
            ReceiptState::Failed => {
                let id = id.to_owned();
                return div()
                    .id("receipt-retry")
                    .action("receipt-retry", t("重新加载"), true)
                    .cursor_pointer()
                    .child(text(t("加载失败，点击重试")))
                    .on_click(cx.listener(move |app, _, _, cx| app.load_receipt(&id, cx)))
                    .into_any_element();
            }
            ReceiptState::Loaded(d) => d,
        };
        let r = &detail.read_receipt;
        if r.unread_count == 0 && r.read_count == 0 {
            return text(t("暂无已读信息"));
        }
        if r.read_count == 0 {
            return text(t("全部成员未读"));
        }
        if r.unread_count == 0 {
            return text(t("全部成员已读"));
        }
        let column = |key: &'static str, label: &str, count: u32, users: &[String]| {
            let title = tr_format!("{label}{count}人", "{label} ({count})");
            div()
                .id(key)
                .action(key, title.clone(), false)
                .flex()
                .flex_col()
                .w(px(150.))
                .h(px(200.))
                .pt(px(5.))
                .child(
                    div()
                        .text_center()
                        .text_size(px(14.))
                        .h(px(20.))
                        .line_height(px(20.))
                        .child(title),
                )
                .child(
                    div()
                        .id("receipt-scroll")
                        .min_h(px(0.))
                        .flex_1()
                        .overflow_y_scroll()
                        .children(users.iter().enumerate().map(|(i, account)| {
                            let name = self
                                .store
                                .directory
                                .friend(account)
                                .map(|f| f.title.clone())
                                .or_else(|| {
                                    self.store
                                        .messages
                                        .roster()
                                        .iter()
                                        .find(|m| &m.account_id == account)
                                        .and_then(|m| m.team_nick.clone())
                                })
                                .filter(|s| !s.is_empty())
                                .unwrap_or_else(|| account.clone());
                            let target = account.clone();
                            div()
                                .id((key, i))
                                .action(format!("{key}-{i}"), name.clone(), true)
                                .flex()
                                .items_center()
                                .h(px(50.))
                                .px(px(3.))
                                .gap(px(6.))
                                .cursor_pointer()
                                .hover(|s| s.bg(rgb(0xf5f5f5)))
                                .child(self.user_avatar(account, &name, 32.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .truncate()
                                        .text_size(px(14.))
                                        .child(name),
                                )
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    cx.stop_propagation();
                                    app.open_card(target.clone(), cx)
                                }))
                        })),
                )
        };
        div()
            .flex()
            .text_color(rgb(0))
            .child(column(
                "receipt-unread",
                t("未读"),
                r.unread_count,
                &detail.unread_account_list,
            ))
            .child(column(
                "receipt-read",
                t("已读"),
                r.read_count,
                &detail.read_account_list,
            ))
            .into_any_element()
    }
}
