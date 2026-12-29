//! Favorites and transcript rows share attachment handling without selecting a chat.
use super::*;
impl ImKitApp {
    pub(super) fn load_collections(&mut self, more: bool, cx: &mut Context<Self>) {
        let Some(page) = self.store.collections.begin(more) else {
            return;
        };
        self.run_request(
            cx,
            async move {
                let result = page.load().await;
                (page, result)
            },
            move |app, (page, result), cx| {
                if !app.store.collections.finish(page, result.ok()) {
                    app.load_collections(false, cx);
                }
            },
        );
        cx.notify();
    }

    pub(super) fn embedded_media(
        &self,
        prefix: &'static str,
        i: usize,
        key: String,
        item: &AttachmentPreview,
        cx: &Context<Self>,
    ) -> AnyElement {
        let enabled = sdk::is_nos_url(&item.url);
        let content = match item.kind.as_str() {
            "图片" if enabled => div()
                .w(px(if item.height > 0 && item.width > 0 {
                    (180. * item.width as f32 / item.height as f32).clamp(80., 540.)
                } else {
                    180.
                }))
                .max_w_full()
                .h(px(180.))
                .child(ui::media::Photo {
                    local: String::new(),
                    url: item.url.clone(),
                    large: false,
                })
                .into_any_element(),
            "音频" if enabled => self.audio_bubble(&key, item, false).into_any_element(),
            "视频" if enabled => self.video_bubble(item).into_any_element(),
            "文件" => ui::media::file_card(item, None).into_any_element(),
            _ => div()
                .child(tr_format!(
                    "[{}] 暂无可用资源",
                    "[{}] Resource unavailable",
                    t(&item.kind)
                ))
                .into_any_element(),
        };
        let item = item.clone();
        div()
            .id((prefix, i))
            .action(format!("{prefix}-{i}"), t("查看附件"), enabled)
            .when(enabled, |v| {
                v.cursor_pointer()
                    .hover(|v| v.opacity(0.8))
                    .on_click(cx.listener(move |app, _, _, cx| {
                        if item.kind == "文件" {
                            app.save_transcript_file(item.clone(), cx);
                        } else {
                            app.present_attachment(key.clone(), None, item.clone(), cx);
                        }
                    }))
            })
            .child(content)
            .into_any_element()
    }

    pub(super) fn render_collections(&self, cx: &Context<Self>) -> AnyElement {
        let data = &self.store.collections;
        let list = div()
            .id("collection-page-scroll")
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .track_scroll(&self.collection_scroll)
            .on_scroll_wheel(cx.listener(|_, _, window, cx| {
                cx.defer_in(window, |app, _, cx| {
                    let scroll = &app.collection_scroll;
                    if app.page == Page::Collections
                        && scroll.max_offset().height + scroll.offset().y <= px(70.)
                        && !app.store.collections.failed()
                    {
                        app.load_collections(true, cx);
                    }
                })
            }))
            .py(px(8.))
            .children(data.rows().iter().enumerate().map(|(i, row)| {
                let id = row.source.collection_id.clone();
                let message = row.message.as_ref();
                let content = if let Some(card) =
                    message.and_then(|m| store::MergeCard::from_message(&m.source))
                {
                    self.render_merge_card(card, i, cx)
                } else if let Some(media) = message.and_then(|m| m.attachment.as_ref()) {
                    self.embedded_media(
                        "collection-media",
                        i,
                        format!("collection-{id}"),
                        media,
                        cx,
                    )
                } else {
                    ui::emoji::message(&row.text)
                };
                let time = if row.source.update_time != 0 {
                    row.source.update_time
                } else {
                    row.source.create_time
                };
                div()
                    .id(("collection-page-item", i))
                    .mt(px(20.))
                    .mx(px(40.))
                    .p(px(24.))
                    .rounded(px(10.))
                    .bg(rgb(PANEL))
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(12.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .text_size(px(14.))
                                    .line_height(px(22.))
                                    .child(content),
                            )
                            .child(
                                div()
                                    .id(("collection-more", i))
                                    .action(format!("collection-more-{i}"), t("更多"), true)
                                    .px(px(8.))
                                    .py(px(4.))
                                    .rounded(px(4.))
                                    .cursor_pointer()
                                    .hover(|v| v.bg(rgb(0xe9ecef)))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(rgb(0x666666))
                                    .text_size(px(18.))
                                    .child("...")
                                    .on_click(cx.listener(
                                        move |app, event: &gpui::ClickEvent, _, cx| {
                                            app.popup(
                                                ChatPopup::Collection(id.clone()),
                                                event.position(),
                                                cx,
                                            )
                                        },
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .mt(px(8.))
                            .flex()
                            .justify_between()
                            .items_center()
                            .text_size(px(12.))
                            .text_color(rgb(0x999999))
                            .child(div().flex_1().truncate().child(row.sender.clone()))
                            .child(format_time(time)),
                    )
            }))
            .when(
                data.rows().is_empty() && !data.loading() && !data.failed(),
                |v| {
                    v.child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .pt(px(10.))
                            .text_sm()
                            .text_color(rgb(0xa6adb6))
                            .child(electron_img("empty.png").w(px(125.)).h(px(100.)))
                            .child(t("暂无收藏")),
                    )
                },
            )
            .when(data.loading(), |v| {
                v.child(
                    div()
                        .p(px(16.))
                        .text_center()
                        .text_sm()
                        .text_color(rgb(SUBTEXT))
                        .child(t("加载中…")),
                )
            })
            .when(!data.loading() && (data.more() || data.failed()), |v| {
                let more = data.more() && !data.rows().is_empty();
                let label = if data.failed() {
                    t("加载失败，点击重试")
                } else {
                    t("加载更多")
                };
                v.child(
                    div()
                        .id("collections-more")
                        .action("collections-more", label, true)
                        .text_center()
                        .text_sm()
                        .p(px(16.))
                        .cursor_pointer()
                        .text_color(rgb(BLUE))
                        .child(label)
                        .on_click(cx.listener(move |app, _, _, cx| app.load_collections(more, cx))),
                )
            });
        div()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .flex()
            .flex_col()
            .bg(rgb(0xf6f8fa))
            .child(
                div()
                    .p(px(16.))
                    .border_b_1()
                    .border_color(rgb(0xf0f0f0))
                    .text_size(px(18.))
                    .font_weight(gpui::FontWeight(600.))
                    .text_color(rgb(0))
                    .child(t("收藏")),
            )
            .child(list)
            .into_any_element()
    }
}
