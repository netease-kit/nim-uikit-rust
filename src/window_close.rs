//! A close request is local to this window. The application quit command
//! always bypasses the prompt, including when the window is minimized.
use super::*;
use store::ClosePreference::{self, Ask, Minimize, Quit};

#[derive(Default)]
pub(super) struct CloseUi {
    pub prompt: Option<Prompt>,
    pub menu: Option<ClosePreference>,
}

pub(super) struct Prompt {
    action: ClosePreference,
    remember: bool,
    previous_focus: Option<FocusHandle>,
    previous_layer: ChatLayer,
}

#[cfg(target_os = "macos")]
const MINIMIZE_LABEL: &str = "最小化到程序坞";
#[cfg(not(target_os = "macos"))]
const MINIMIZE_LABEL: &str = "最小化到任务栏";

fn label(value: ClosePreference) -> &'static str {
    match value {
        Ask => t("默认（每次询问）"),
        Minimize => t(MINIMIZE_LABEL),
        Quit => t("退出应用"),
    }
}

fn minimize(window: &Window) {
    // The virtual GPUI platform has no OS window and minimize() panics.
    if !cfg!(test) {
        window.minimize_window();
    }
}

impl ImKitApp {
    pub(super) fn observe_close(window: &Window, view: &Entity<Self>, cx: &App) {
        let view = view.downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            view.update(cx, |app, cx| app.request_close(window, cx))
                .unwrap_or(true)
        });
    }

    pub(super) fn request_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.page == Page::Login {
            return true;
        }
        match self.desktop.close_preference {
            Quit => return true,
            Minimize => minimize(window),
            Ask if self.close_ui.prompt.is_none() => {
                self.resize_origin = None;
                self.close_ui.menu = None;
                self.close_ui.prompt = Some(Prompt {
                    action: Quit,
                    remember: false,
                    previous_focus: window.focused(cx),
                    previous_layer: self.chat_layer,
                });
                window.focus(&self.chat_focus);
                cx.notify();
            }
            Ask => {}
        }
        false
    }

    fn save_close_preference(&mut self, value: ClosePreference, cx: &mut Context<Self>) {
        let mut prefs = self.desktop;
        prefs.close_preference = value;
        self.close_ui.menu = None;
        if !cfg!(test) && prefs.save(&sdk::data_dir()).is_err() {
            self.show_toast(ToastKind::Error, t("设置保存失败"), cx);
            return;
        }
        self.desktop = prefs;
        if self.settings_modal_open {
            self.show_toast(ToastKind::Success, t("保存成功"), cx);
        }
        cx.notify();
    }

    fn finish_close(&mut self, confirm: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(prompt) = self.close_ui.prompt.take() else {
            return;
        };
        if prompt.previous_layer == self.chat_layer
            && let Some(focus) = prompt.previous_focus
        {
            window.focus(&focus);
        }
        cx.notify();
        if !confirm {
            return;
        }
        if prompt.remember {
            self.save_close_preference(prompt.action, cx);
        }
        match prompt.action {
            Minimize => minimize(window),
            Quit => cx.quit(),
            Ask => {}
        }
    }

    pub(super) fn close_keys(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(prompt) = &mut self.close_ui.prompt {
            match key {
                "escape" => self.finish_close(false, window, cx),
                "enter" => self.finish_close(true, window, cx),
                "up" | "left" | "down" | "right" => {
                    prompt.action = if prompt.action == Quit {
                        Minimize
                    } else {
                        Quit
                    };
                }
                "space" => prompt.remember = !prompt.remember,
                _ => {}
            }
        } else if let Some(option) = self.close_ui.menu {
            self.close_ui.menu = match key {
                "escape" | "tab" => None,
                "up" => Some(match option {
                    Ask => Quit,
                    Minimize => Ask,
                    Quit => Minimize,
                }),
                "down" => Some(match option {
                    Ask => Minimize,
                    Minimize => Quit,
                    Quit => Ask,
                }),
                "enter" | "space" => {
                    self.save_close_preference(option, cx);
                    None
                }
                _ => Some(option),
            }
        } else {
            return false;
        }
        cx.stop_propagation();
        cx.notify();
        true
    }

    pub(super) fn close_select(&self, cx: &Context<Self>) -> impl IntoElement {
        let current = label(self.desktop.close_preference);
        ui::components::dropdown_trigger(
            "close-select",
            current,
            self.close_ui.menu.is_some(),
            false,
        )
        .action("close-select", current, true)
        .w(px(184.))
        .h(px(34.))
        .text_size(px(14.))
        .rounded(px(4.))
        .on_click(cx.listener(|app, _, _, cx| {
            app.close_ui.menu = Some(app.desktop.close_preference);
            cx.notify();
        }))
    }

    pub(super) fn close_menu(
        &self,
        active: ClosePreference,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let mut menu = ui::components::menu("close-pref-menu")
            .absolute()
            .right(px(30.))
            .top(px(236.))
            .w(px(184.))
            .occlude();
        for (id, value) in [
            ("close-ask", Ask),
            ("close-minimize", Minimize),
            ("close-quit", Quit),
        ] {
            menu = menu.child(
                ui::components::menu_item_with_check(
                    id,
                    label(value),
                    self.desktop.close_preference == value,
                    false,
                )
                .action(id, label(value), true)
                .when(active == value, |item| item.bg(rgb(HEADER)))
                .on_click(cx.listener(move |app, _, _, cx| {
                    cx.stop_propagation();
                    app.save_close_preference(value, cx);
                })),
            );
        }
        div()
            .id("close-pref-overlay")
            .absolute()
            .inset_0()
            .occlude()
            .on_click(cx.listener(|app, _, _, cx| {
                cx.stop_propagation();
                app.close_ui.menu = None;
                cx.notify();
            }))
            .child(menu)
    }

    pub(super) fn render_close_prompt(&self, prompt: &Prompt, cx: &Context<Self>) -> AnyElement {
        let option = |id, value| {
            ui::components::radio(id, label(value), prompt.action == value)
                .action(id, label(value), true)
                .h(px(20.))
                .on_click(cx.listener(move |app, _, _, cx| {
                    if let Some(p) = &mut app.close_ui.prompt {
                        p.action = value
                    }
                    cx.notify();
                }))
        };
        let button = |id, text, confirm| {
            ui::button(
                id,
                text,
                if confirm {
                    ui::ButtonVariant::Primary
                } else {
                    ui::ButtonVariant::Default
                },
                ui::ButtonSize::Small,
                false,
                false,
            )
            .rounded(px(4.))
            .min_w(px(64.))
            .on_click(cx.listener(move |app, _, window, cx| app.finish_close(confirm, window, cx)))
        };
        ui::modal_backdrop("window-close-mask")
            .occlude()
            .when(ui::targets::enabled(), |v| {
                v.child(ui::targets::start_layer())
            })
            .child(
                ui::modal_panel()
                    .id("window-close-dialog")
                    .border_0()
                    .action("window-close-dialog", t("关闭窗口"), true)
                    .w(px(460.))
                    .h(px(270.))
                    .max_w_full()
                    .max_h_full()
                    .p(px(20.))
                    .gap(px(0.))
                    .rounded(px(6.))
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(gpui::FontWeight(500.))
                            .child(t("关闭窗口")),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .gap(px(12.))
                            .px(px(20.))
                            .pt(px(26.))
                            .child(electron_img("icon-warning.png").mt(px(2.)).size(px(48.)))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .text_size(px(14.))
                                            .text_color(rgb(0x333333))
                                            .mb(px(2.))
                                            .child(t("选择关闭方式")),
                                    )
                                    .child(option("choose-minimize", Minimize))
                                    .child(option("choose-quit", Quit)),
                            ),
                    )
                    .child(
                        div()
                            .border_t_1()
                            .border_color(rgb(0xe8e8e8))
                            .pt(px(10.))
                            .pl(px(12.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                ui::components::checkbox(
                                    "remember-close",
                                    t("记住我的选择"),
                                    prompt.remember,
                                    false,
                                )
                                .text_size(px(13.))
                                .text_color(rgb(0x666666))
                                .action("remember-close", t("记住我的选择"), true)
                                .on_click(cx.listener(
                                    |app, _, _, cx| {
                                        if let Some(p) = &mut app.close_ui.prompt {
                                            p.remember = !p.remember
                                        }
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(div().flex_1())
                            .child(button("cancel-close", t("取消"), false))
                            .child(button("confirm-close", t("确定"), true)),
                    ),
            )
            .into_any_element()
    }
}
