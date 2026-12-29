//! Header search opens one focused editor over any page. Typing filters the
//! address book locally. Only an explicit submit starts an SDK message search.
use super::*;

impl ImKitApp {
    pub(super) fn show_search(&mut self, cx: &mut Context<Self>) {
        self.search_open = true;
        self.chat_popup = None;
        self.add_menu_open = false;
        self.settings_menu_open = false;
        self.conversation_group_dropdown_open = false;
        self.store.messages.clear_search();
        self.set_text_input_value("search-input", "", cx);
        cx.notify();
    }
    pub(super) fn close_search(&mut self, cx: &mut Context<Self>) {
        self.search_open = false;
        self.set_text_input_value("search-input", "", cx);
        self.store.messages.clear_search();
        cx.notify();
    }
    pub(super) fn search_trigger(&self, cx: &Context<Self>) -> AnyElement {
        div()
            .id("header-search")
            .action("search-input", t("搜索"), true)
            .flex_1()
            .h(px(38.))
            .flex()
            .justify_center()
            .items_center()
            .bg(rgb(PANEL))
            .rounded(px(4.))
            .text_color(rgb(0xb3b7bc))
            .text_size(px(14.))
            .gap(px(5.))
            .cursor_pointer()
            .child(electron_img("icon-sousuo.png").size(px(14.)).opacity(0.58))
            .child(t("搜索"))
            .on_click(cx.listener(|a, _, _, cx| a.show_search(cx)))
            .into_any_element()
    }
    pub(super) fn search_modal(&self, cx: &Context<Self>) -> AnyElement {
        let groups = self.store.directory.search_sections(&self.search);
        let mut items = Vec::new();
        let mut i = 0usize;
        for (name, rows) in groups {
            if rows.is_empty() {
                continue;
            }
            items.push(
                div()
                    .h(px(30.))
                    .pl(px(10.))
                    .flex()
                    .items_center()
                    .text_size(px(14.))
                    .text_color(rgb(0xc0c0c1))
                    .border_b_1()
                    .border_color(rgb(0xc0c0c1))
                    .child(t(name))
                    .into_any_element(),
            );
            for row in rows {
                let chat = row.conversation_id(self.store.account());
                let title = row.title.clone();
                let account = row.id.clone();
                items.push(
                    div()
                        .id(("directory-result", i))
                        .action(format!("directory-result-{i}"), title.clone(), true)
                        .flex()
                        .items_center()
                        .h(px(50.))
                        .pl(px(5.))
                        .rounded(px(6.))
                        .gap(px(16.))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(0xf5f7fa)))
                        .child(self.conversation_avatar(&chat, &title, 36.))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .truncate()
                                .text_size(px(14.))
                                .child(title.clone()),
                        )
                        .on_click(cx.listener(move |a, _, _, cx| {
                            a.close_search(cx);
                            a.store.messages.end_selection();
                            a.open_chat(chat.clone(), account.clone(), title.clone(), cx)
                        }))
                        .into_any_element(),
                );
                i += 1;
            }
        }
        let s = &self.store.messages;
        let has_messages = s.search_status().is_some() || !s.search_results().is_empty();
        let results = if has_messages {
            self.global_message_results(cx)
        } else {
            div()
                .id("directory-results")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .when(items.is_empty() && !self.search.trim().is_empty(), |v| {
                    v.child(
                        div()
                            .mt(px(70.))
                            .text_center()
                            .text_color(rgb(SUBTEXT))
                            .child(t("暂无搜索结果")),
                    )
                })
                .children(items)
                .into_any_element()
        };
        let panel = div()
            .id("global-search-panel")
            .action("global-search-panel", t("搜索"), false)
            .w(px(800.))
            .max_w_full()
            .h(px(450.))
            .max_h_full()
            .flex()
            .flex_col()
            .occlude()
            .rounded(px(8.))
            .bg(rgb(PANEL))
            .shadow_lg()
            .pt(px(20.))
            .pl(px(10.))
            .pr(px(16.))
            .pb(px(10.))
            .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(8.))
                    .mb(px(10.))
                    .child(div().flex_1().min_w(px(0.)).child(self.search_input(cx)))
                    .when(!self.search.trim().is_empty(), |v| {
                        v.child(
                            ui::button(
                                "global-find-messages",
                                t("查找聊天记录"),
                                ui::ButtonVariant::Text,
                                ui::ButtonSize::Medium,
                                false,
                                false,
                            )
                            .on_click(cx.listener(|a, _, _, cx| a.search_messages(true, cx))),
                        )
                    }),
            )
            .child(results);
        ui::modal_backdrop("global-search-overlay")
            .occlude()
            .items_start()
            .pt(px(100.))
            .px(px(16.))
            .pb(px(12.))
            .on_click(cx.listener(|a, _, _, cx| a.close_search(cx)))
            .child(panel)
            .into_any_element()
    }
}
impl ImKitApp {
    fn global_message_results(&self, cx: &Context<Self>) -> AnyElement {
        let search_results = self
            .store
            .messages
            .search_results()
            .iter()
            .enumerate()
            .fold(
                ui::components::list("message-search-items")
                    .min_h(px(0.))
                    .flex_1()
                    .gap(px(4.0)),
                |list, (index, message)| {
                    list.child(
                        ui::components::list_item(("message-search-result", index), false, 34.0)
                            .action(format!("search-result-{index}"), t("查看消息"), true)
                            .bg(rgb(PANEL_MUTED))
                            .text_sm()
                            .text_color(rgb(TEXT))
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.search_open = false;
                                app.active_tab = MainTab::Conversations;
                                app.page = Page::Conversations;
                                app.store.messages.end_selection();
                                app.jump_to_result(index, cx);
                                app.set_text_input_value("search-input", "", cx);
                            }))
                            .child(format!(
                                "{} · {} · {}",
                                message.sender,
                                format_time(message.timestamp),
                                message.text
                            )),
                    )
                },
            );
        let search_results = search_results.when(self.store.messages.has_next_page(), |v| {
            v.child(
                ui::button(
                    "global-more",
                    t("加载更多"),
                    ui::ButtonVariant::Text,
                    ui::ButtonSize::Medium,
                    false,
                    false,
                )
                .on_click(cx.listener(|app, _, _, cx| app.load_more_results(cx))),
            )
        });
        let search_results =
            search_results.when_some(self.store.messages.search_status(), |list, status| {
                list.child(
                    div()
                        .text_sm()
                        .text_color(rgb(SUBTEXT))
                        .child(t(status).to_owned()),
                )
            });
        search_results.into_any_element()
    }
}
