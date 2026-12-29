//! The macOS application menu is available on the login screen as well as in chat.
use super::*;

gpui::actions!(app, [ShowAbout, ShowWindow]);

pub(super) struct About {
    focus: Option<FocusHandle>,
    page: Page,
    layer: ChatLayer,
}

impl ImKitApp {
    // This is only called in response to an explicit application/Dock menu action.
    fn show_from_menu(window: &Window, cx: &mut App) {
        if !cfg!(test) && !window.is_window_active() {
            cx.activate(false);
            window.activate_window();
        }
    }

    pub(super) fn bind_desktop_menu(handle: AnyWindowHandle, cx: &mut App) {
        cx.on_action(move |_: &ShowWindow, cx| {
            cx.defer(move |cx| {
                let _ = handle.update(cx, |_, window, cx| Self::show_from_menu(window, cx));
            });
        });
        cx.on_action(move |_: &ShowAbout, cx| {
            cx.defer(move |cx| {
                let _ = handle.update(cx, |root, window, cx| {
                    Self::show_from_menu(window, cx);
                    let Ok(view) = root.downcast::<ImKitApp>() else {
                        return;
                    };
                    view.update(cx, |app, cx| {
                        if app.about.is_some() || app.close_ui.prompt.is_some() {
                            return;
                        }
                        app.resize_origin = None;
                        app.close_ui.menu = None;
                        app.about = Some(About {
                            focus: window.focused(cx),
                            page: app.page,
                            layer: app.chat_layer,
                        });
                        window.focus(&app.chat_focus);
                        cx.notify();
                    });
                });
            });
        });
    }

    pub(super) fn dismiss_about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(previous) = self.about.take()
            && previous.page == self.page
            && previous.layer == self.chat_layer
            && let Some(focus) = previous.focus
        {
            window.focus(&focus);
        }
        cx.notify();
    }

    pub(super) fn about_panel(&self, cx: &Context<Self>) -> impl IntoElement {
        let mut body = div()
            .id("about-body")
            .overflow_y_scroll()
            .min_h(px(0.))
            .px(px(40.))
            .py(px(20.))
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .pb(px(24.))
                    .mb(px(12.))
                    .border_b_1()
                    .border_color(rgb(0xe0e0e0))
                    .child(
                        electron_img("about-logo.png")
                            .size(px(80.))
                            .rounded(px(16.)),
                    )
                    .child(
                        div()
                            .mt(px(16.))
                            .mb(px(8.))
                            .text_size(px(24.))
                            .line_height(px(30.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(t("云信 IM UIKit")),
                    )
                    .child(
                        div()
                            .id("about-version")
                            .action("about-version", env!("CARGO_PKG_VERSION"), false)
                            .text_color(rgb(0x666666))
                            .child(format!("{} {}", t("版本"), env!("CARGO_PKG_VERSION"))),
                    ),
            );
        for (key, name, value, url) in [
            (
                "about-description",
                t("应用描述"),
                t("网易云信 Rune IMUIKit"),
                None,
            ),
            ("about-developer", t("开发团队"), "Yunxin", None),
            (
                "about-contact",
                t("联系我们"),
                "im@service.netease.com",
                Some("mailto:im@service.netease.com"),
            ),
            (
                "about-website",
                t("官方网站"),
                "https://yunxin.163.com",
                Some("https://yunxin.163.com"),
            ),
        ] {
            body = body.child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(name),
                    )
                    .child(
                        div()
                            .id(key)
                            .action(key, value, url.is_some())
                            .text_color(rgb(0x666666))
                            .when_some(url, |link, url| {
                                link.cursor_pointer()
                                    .text_color(rgb(0x667eea))
                                    .hover(|s| s.text_color(rgb(0x764ba2)).underline())
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        cx.stop_propagation();
                                        cx.open_url(url);
                                    }))
                            })
                            .child(value),
                    ),
            );
        }
        ui::modal_backdrop("about-mask")
            .occlude()
            .when(ui::targets::enabled(), |v| {
                v.child(ui::targets::start_layer())
            })
            .on_click(cx.listener(|app, _, window, cx| app.dismiss_about(window, cx)))
            .child(
                ui::modal_panel()
                    .id("about-panel")
                    .action("about-panel", t("关于"), false)
                    .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
                    .border_0()
                    .rounded(px(6.))
                    .w(px(600.))
                    .max_w(gpui::relative(0.9))
                    .max_h(gpui::relative(0.9))
                    .gap(px(0.))
                    .p(px(0.))
                    .text_size(px(14.))
                    .line_height(px(22.))
                    .text_color(rgb(0x333333))
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_between()
                            .pl(px(20.))
                            .pr(px(16.))
                            .py(px(16.))
                            .text_size(px(16.))
                            .font_weight(gpui::FontWeight(500.))
                            .text_color(rgb(0))
                            .child(t("关于"))
                            .child(
                                ui::components::icon_button_image(
                                    "about-close",
                                    electron_image_source("icon-guanbi.png"),
                                    14.,
                                    false,
                                )
                                .action("about-close", t("关闭"), true)
                                .on_click(cx.listener(
                                    |app, _, window, cx| {
                                        cx.stop_propagation();
                                        app.dismiss_about(window, cx);
                                    },
                                )),
                            ),
                    )
                    .child(body),
            )
    }
}
