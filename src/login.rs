use super::*;
impl ImKitApp {
    fn fixed_login_field(
        &self,
        label: &'static str,
        field: LoginField,
        cx: &Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(14.0))
                    .line_height(px(20.))
                    .text_color(rgb(0x1f2329))
                    .child(label),
            )
            .child(self.login_input(field, cx))
            .into_any_element()
    }

    pub(super) fn render_fixed_login(&self, cx: &Context<Self>) -> AnyElement {
        let fields = [
            (t("应用 ID（AppKey）"), LoginField::AppKey),
            (t("账号"), LoginField::Account),
            (t("登录令牌"), LoginField::Token),
        ];
        let missing = fields
            .iter()
            .filter(|(_, field)| self.field_value(*field).trim().is_empty())
            .map(|(label, _)| *label)
            .collect::<Vec<_>>();
        let notice = if !self.login_error.is_empty() {
            Some(ui::i18n::diagnostic(&self.login_error))
        } else if missing.is_empty() {
            None
        } else {
            let names = missing.join(if ui::i18n::english() { ", " } else { "、" });
            Some(tr_format!("请补全：{names}", "Complete: {names}"))
        };
        let error = notice.map(|message| {
            div()
                .id("login-alert")
                .action("login-alert", message.clone(), false)
                .flex_shrink_0()
                .mt(px(16.0))
                .px(px(12.0))
                .py(px(10.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(rgb(0xFED7AA))
                .bg(rgb(0xFFF7ED))
                .text_size(px(13.0))
                .line_height(px(19.))
                .text_color(rgb(0x9A3412))
                .child(message)
        });
        let submit = ui::button(
            "login",
            if self.login_busy {
                t("登录中…")
            } else {
                t("登录")
            },
            ui::ButtonVariant::Login,
            ui::ButtonSize::Large,
            !self.can_submit_login(),
            false,
        )
        .flex_shrink_0()
        .px(px(15.))
        .w_full()
        .mt(px(16.0))
        .on_click(cx.listener(|app, _, _, cx| {
            if app.can_submit_login() {
                app.login(cx);
            }
        }));

        let card = div()
            .id("fixed-login")
            .action("fixed-login", t("固定账号登录"), false)
            .w(px(520.0))
            .h(px(510.0))
            .pt(px(44.0))
            .pr(px(30.0))
            .pb(px(52.0))
            .pl(px(30.0))
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(0xEBEDF0))
            .rounded(px(8.0))
            .shadow_sm()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w(px(360.0))
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_color(rgb(0x1F2329))
                            .text_size(px(21.0))
                            .line_height(px(29.))
                            .font_weight(gpui::FontWeight(600.0))
                            .text_center()
                            .child(t("固定账号登录")),
                    )
                    .child(
                        div()
                            .mt(px(8.0))
                            .mb(px(24.0))
                            .text_size(px(14.))
                            .line_height(px(22.))
                            .text_color(rgb(0x646A73))
                            .text_center()
                            .child(t("输入应用 ID（AppKey）、账号和登录令牌")),
                    )
                    .child(
                        div().flex().flex_col().gap(px(16.0)).children(
                            fields
                                .into_iter()
                                .map(|(label, field)| self.fixed_login_field(label, field, cx)),
                        ),
                    )
                    .children(error)
                    .child(submit),
            );
        div()
            .size_full()
            .relative()
            .bg(rgb(0xFFFFFF))
            .child(
                electron_img("login-bg.png")
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            )
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(card),
            )
            .into_any_element()
    }

    pub(super) fn observe_login_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for id in ["login-mobile", "login-sms-code"] {
            let focus = self.text_inputs[id].read(cx).focus_handle();
            cx.on_blur(&focus, window, move |app, window, cx| {
                if app.page != Page::Login || app.login_mode != LoginMode::Sms {
                    return;
                }
                if id == "login-mobile" {
                    app.mobile_blurred = true;
                } else {
                    app.sms_blurred = true;
                }
                // The current frame has already painted by the time GPUI fires blur.
                cx.defer_in(window, |_, _, cx| cx.notify());
            })
            .detach();
        }
        self.login_observed = true;
    }

    pub(super) fn invalid_login_field(&self, field: LoginField) -> bool {
        match field {
            LoginField::Mobile => {
                self.mobile_blurred && !store::SmsStore::valid_mobile(&self.mobile)
            }
            LoginField::SmsCode => self.sms_blurred && !store::SmsStore::valid_code(&self.sms_code),
            _ => false,
        }
    }

    fn login_tab(&self, mode: LoginMode, cx: &Context<Self>) -> impl IntoElement {
        let (id, label) = match mode {
            LoginMode::Sms => ("login-mode-sms", t("验证码登录")),
            LoginMode::Token => ("login-mode-token", t("账号 Token")),
        };
        let active = self.login_mode == mode;
        ui::components::tab(id, label, active, self.login_busy)
            .action(id, label, !self.login_busy)
            .px(px(0.))
            .h(px(31.))
            .border_0()
            .text_size(px(22.))
            .text_color(rgb(if active { 0 } else { 0x666b73 }))
            .when(active, |v| v.font_weight(gpui::FontWeight(700.)))
            .on_click(cx.listener(move |app, _, window, cx| {
                if app.login_busy {
                    return;
                }
                app.login_mode = mode;
                if mode == LoginMode::Sms {
                    app.set_token_visible(false, cx);
                }
                app.login_error.clear();
                app.sms_blurred = false;
                app.mobile_blurred = false;
                let id = if app.app_key.trim().is_empty() {
                    "login-app-key"
                } else if mode == LoginMode::Sms {
                    "login-mobile"
                } else {
                    "login-account"
                };
                window.focus(&app.text_inputs[id].read(cx).focus_handle());
                cx.notify();
            }))
    }

    fn verification_field(&self, field: LoginField, cx: &Context<Self>) -> impl IntoElement {
        let mobile = field == LoginField::Mobile;
        let error = if mobile {
            t("请输入正确的手机号")
        } else {
            t("请输入正确验证码")
        };
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(self.login_input(field, cx)),
                    )
                    .when(!mobile, |row| {
                        let remaining = self.sms_remaining();
                        let label = if remaining == 0 {
                            t("获取验证码").to_owned()
                        } else {
                            tr_format!("{remaining}秒后重新获取", "Retry in {remaining}s")
                        };
                        let active = self.can_request_sms();
                        row.child(
                            div()
                                .id("send-sms-code")
                                .action("send-sms-code", label.clone(), active)
                                .flex()
                                .items_center()
                                .flex_shrink_0()
                                .h(px(44.))
                                .border_b_1()
                                .border_color(rgb(if self.invalid_login_field(field) {
                                    0xf56c6c
                                } else {
                                    0xdcdfe5
                                }))
                                .text_size(px(14.))
                                .text_color(rgb(if active { 0x337eff } else { 0x666b73 }))
                                .when(active, |v| {
                                    v.cursor_pointer()
                                        .hover(|s| s.text_color(rgb(BLUE)))
                                        .on_click(
                                            cx.listener(|app, _, _, cx| app.request_sms_code(cx)),
                                        )
                                })
                                .child(label),
                        )
                    }),
            )
            .child(
                div()
                    .id(if mobile {
                        "mobile-validation"
                    } else {
                        "sms-validation"
                    })
                    .h(px(20.))
                    .text_size(px(12.))
                    .text_color(rgb(0xf56c6c))
                    .when(self.invalid_login_field(field), |v| {
                        v.action(
                            if mobile {
                                "mobile-invalid"
                            } else {
                                "sms-invalid"
                            },
                            error,
                            false,
                        )
                        .child(error)
                    }),
            )
    }

    fn dynamic_form(&self, cx: &Context<Self>) -> AnyElement {
        let sms = self.login_mode == LoginMode::Sms;
        let configured = !self.sms_api_base_url.trim().is_empty();
        let enabled = self.can_submit_login();
        let note = if !self.login_error.is_empty() {
            ui::i18n::diagnostic(&self.login_error)
        } else if sms && !configured {
            t("请设置 NIM_SMS_API_BASE_URL 后使用手机号登录").to_owned()
        } else {
            String::new()
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .w_full()
            .child(
                div()
                    .w(px(398.))
                    .max_w_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .gap(px(20.))
                            .mb(px(20.))
                            .child(self.login_tab(LoginMode::Sms, cx))
                            .child(self.login_tab(LoginMode::Token, cx)),
                    )
                    .when(sms, |v| {
                        v.child(
                            div()
                                .text_size(px(14.))
                                .line_height(px(20.))
                                .text_color(rgb(0x666666))
                                .mb(px(20.))
                                .child(t("未注册的手机号验证码通过后将自动注册")),
                        )
                    })
                    .child(
                        div()
                            .mb(px(12.))
                            .child(self.login_input(LoginField::AppKey, cx)),
                    )
                    .when(sms, |v| {
                        v.child(self.verification_field(LoginField::Mobile, cx))
                            .child(self.verification_field(LoginField::SmsCode, cx))
                    })
                    .when(!sms, |v| {
                        v.child(
                            div()
                                .mb(px(12.))
                                .child(self.login_input(LoginField::Account, cx)),
                        )
                        .child(
                            div()
                                .mb(px(18.))
                                .child(self.login_input(LoginField::Token, cx)),
                        )
                    })
                    .child(
                        ui::components::checkbox(
                            "remember-login",
                            t("记住登录信息"),
                            self.remember_login,
                            self.login_busy,
                        )
                        .action("remember-login", t("记住登录信息"), !self.login_busy)
                        .text_size(px(13.))
                        .on_click(cx.listener(|app, _, _, cx| {
                            if !app.login_busy {
                                app.remember_login = !app.remember_login;
                                cx.notify()
                            }
                        })),
                    )
                    .child(
                        div()
                            .mt(px(5.))
                            .h(px(34.))
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(rgb(DANGER))
                            .child(note),
                    ),
            )
            .child(
                ui::button(
                    "login",
                    if self.login_busy {
                        t("登录中…")
                    } else {
                        t("登录")
                    },
                    ui::ButtonVariant::Primary,
                    ui::ButtonSize::Large,
                    !enabled,
                    false,
                )
                .w(gpui::relative(0.9))
                .h(px(50.))
                .bg(rgb(0x337eff))
                .text_color(rgb(PANEL))
                .text_size(px(16.))
                .when(enabled, |v| {
                    v.on_click(cx.listener(|app, _, _, cx| match app.login_mode {
                        LoginMode::Token => app.login(cx),
                        LoginMode::Sms => app.login_by_sms_code(cx),
                    }))
                }),
            )
            .into_any_element()
    }

    pub(super) fn render_login(&self, cx: &Context<Self>) -> AnyElement {
        if self.fixed_login_mode {
            return self.render_fixed_login(cx);
        }
        let card = ui::modal_panel()
            .id("dynamic-login")
            .action("dynamic-login", t("登录"), false)
            .w(px(520.))
            .h(px(510.))
            .max_w_full()
            .max_h_full()
            .px(px(30.))
            .py(px(0.))
            .gap(px(0.))
            .rounded(px(8.))
            .border_color(rgb(0xebedf0))
            .items_center();
        div()
            .relative()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(PANEL))
            .child(
                electron_img("login-bg.png")
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            )
            .child(if self.login_welcome {
                card.pt(px(94.))
                    .child(electron_img("welcome.png").w(px(120.)).h(px(154.)))
                    .child(
                        ui::button(
                            "login-welcome",
                            t("注册/登录"),
                            ui::ButtonVariant::Primary,
                            ui::ButtonSize::Large,
                            false,
                            false,
                        )
                        .mt(px(80.))
                        .h(px(50.))
                        .w(gpui::relative(0.9))
                        .text_size(px(16.))
                        .bg(rgb(0x337eff))
                        .on_click(cx.listener(|app, _, window, cx| {
                            app.login_welcome = false;
                            let id = if app.app_key.trim().is_empty() {
                                "login-app-key"
                            } else {
                                "login-mobile"
                            };
                            window.focus(&app.text_inputs[id].read(cx).focus_handle());
                            cx.notify();
                        })),
                    )
                    .child(
                        electron_img("welcome-bottom.png")
                            .absolute()
                            .bottom(px(20.))
                            .w(px(82.))
                            .h(px(20.)),
                    )
            } else {
                card.justify_center().child(self.dynamic_form(cx))
            })
            .into_any_element()
    }
}
