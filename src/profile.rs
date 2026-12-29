//! Profile drafts stay in the window until the user explicitly saves.
use super::*;

impl ImKitApp {
    pub(super) fn fill_profile(&mut self, p: Profile, cx: &mut Context<Self>) {
        self.profile_photo = None;
        self.gender_open = false;
        self.profile_gender = p.gender;
        for (id, value) in [
            ("profile-name", p.name),
            ("profile-sign", p.sign),
            ("profile-mobile", p.mobile),
            ("profile-email", p.email),
        ] {
            self.set_text_input_value(id, value, cx);
        }
    }
    pub(super) fn cancel_profile(&mut self, cx: &mut Context<Self>) {
        if self.profile_saving {
            return;
        }
        self.profile_open = false;
        self.fill_profile(self.store.settings.profile().clone(), cx);
        cx.notify();
    }
    fn choose_profile_photo(&mut self, cx: &mut Context<Self>) {
        if self.profile_saving || cfg!(test) {
            return;
        }
        if let Some(path) = rfd::FileDialog::new()
            .add_filter(t("图片"), &["jpg", "jpeg", "png", "webp", "gif"])
            .pick_file()
        {
            if image::image_dimensions(&path).is_err() {
                self.show_toast(ToastKind::Error, t("图片加载失败"), cx);
                return;
            }
            self.profile_photo = Some(path);
            cx.notify();
        }
    }
    pub(super) fn save_profile(&mut self, cx: &mut Context<Self>) {
        if self.profile_saving {
            return;
        }
        let old = self.store.settings.profile().clone();
        // Older clients may have stored text longer than today's field limit.
        // Keep the server value verbatim when the field has not been edited.
        let field = |key: &str, original: &String| {
            let input = self.text_inputs[key].read(cx);
            if input.represents(original) {
                original.clone()
            } else {
                input.value().to_owned()
            }
        };
        let draft = Profile {
            name: field("profile-name", &old.name),
            sign: field("profile-sign", &old.sign),
            mobile: field("profile-mobile", &old.mobile),
            email: field("profile-email", &old.email),
            gender: self.profile_gender,
            avatar: old.avatar.clone(),
        };
        self.profile_saving = true;
        self.run_request(
            cx,
            draft.save(old, self.profile_photo.clone()),
            |app, result, cx| {
                app.profile_saving = false;
                match result {
                    Ok(saved) => {
                        app.store.settings.set_profile(saved.clone());
                        app.fill_profile(saved, cx);
                        app.profile_open = false;
                        app.show_toast(ToastKind::Success, t("个人资料已更新"), cx);
                    }
                    Err(e) => app.show_toast(
                        ToastKind::Error,
                        tr_format!("更新个人资料失败：{e}", "Failed to update profile: {e}"),
                        cx,
                    ),
                }
            },
        );
        cx.notify();
    }

    pub(super) fn profile_dialog(&self, cx: &Context<Self>) -> AnyElement {
        let busy = self.profile_saving;
        let label = |name: &'static str| {
            div()
                .w(px(64.))
                .text_size(px(16.))
                .flex_shrink_0()
                .text_color(rgb(0x111111))
                .child(t(name))
        };
        let row = || {
            div()
                .flex()
                .items_center()
                .px(px(25.))
                .gap(px(10.))
                .min_h(px(50.))
                .flex_shrink_0()
        };
        let picture = if let Some(path) = &self.profile_photo {
            gpui::img(path.clone())
                .size(px(60.))
                .rounded_full()
                .object_fit(gpui::ObjectFit::Cover)
                .into_any_element()
        } else {
            self.user_avatar(self.store.account(), &self.profile_name, 60.)
                .into_any_element()
        };
        let names = ["未知", "男", "女"];
        let gender = names
            .get(self.profile_gender as usize)
            .copied()
            .unwrap_or(names[0]);
        let name = &self.store.settings.profile().name;
        ui::modal_backdrop("profile-mask")
            .occlude()
            .bg(rgba(0x0000004d))
            .flex_col()
            .justify_start()
            .pt(px(80.))
            .on_click(cx.listener(|app, _, _, cx| app.cancel_profile(cx)))
            .child(
                div()
                    .id("profile-dialog")
                    .action("profile-dialog", t("个人信息"), true)
                    .bg(rgb(PANEL))
                    .rounded(px(8.))
                    .shadow_lg()
                    .w(px(400.))
                    .max_w(gpui::relative(0.9))
                    .max_h(gpui::relative(0.98))
                    .overflow_y_scroll()
                    .text_size(px(14.))
                    .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
                    .child(div().h(px(90.)).bg(gpui::linear_gradient(
                        135.,
                        gpui::linear_color_stop(rgb(0x667eea), 0.),
                        gpui::linear_color_stop(rgb(0x764ba2), 1.),
                    )))
                    .child(
                        row()
                            .mt(px(-20.))
                            .mb(px(14.))
                            .id("profile-avatar")
                            .action("profile-avatar", t("上传头像"), !busy)
                            .cursor_pointer()
                            .child(
                                div()
                                    .p(px(3.))
                                    .bg(rgb(PANEL))
                                    .shadow_sm()
                                    .rounded_full()
                                    .child(picture),
                            )
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(if name.is_empty() {
                                        self.store.account().to_owned()
                                    } else {
                                        name.clone()
                                    }),
                            )
                            .on_click(cx.listener(|app, _, _, cx| app.choose_profile_photo(cx))),
                    )
                    .child(
                        row().child(label("昵称")).child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .child(self.dialog_input("profile-name", cx)),
                        ),
                    )
                    .child(
                        row().child(label("账号")).child(
                            div()
                                .flex_1()
                                .truncate()
                                .text_color(rgb(SUBTEXT))
                                .child(self.store.account().to_owned()),
                        ),
                    )
                    .child(
                        row().child(label("性别")).child(
                            ui::components::dropdown_trigger(
                                "profile-gender",
                                t(gender),
                                self.gender_open,
                                busy,
                            )
                            .action("profile-gender", t(gender), !busy)
                            .flex_1()
                            .on_click(cx.listener(|app, _, _, cx| {
                                if !app.profile_saving {
                                    app.gender_open = !app.gender_open;
                                    cx.notify();
                                }
                            })),
                        ),
                    )
                    .when(self.gender_open, |v| {
                        v.child(div().ml(px(98.)).mr(px(24.)).children(
                            names.into_iter().enumerate().map(|(i, name)| {
                                ui::components::list_item(
                                    ("gender", i),
                                    self.profile_gender == i as u32,
                                    32.,
                                )
                                .action(format!("gender-{i}"), t(name), !busy)
                                .child(t(name))
                                .on_click(cx.listener(
                                    move |app, _, _, cx| {
                                        if !app.profile_saving {
                                            app.gender_open = false;
                                            app.profile_gender = i as u32;
                                            cx.notify();
                                        }
                                    },
                                ))
                            }),
                        ))
                    })
                    .children(
                        [
                            ("手机", "profile-mobile"),
                            ("邮箱", "profile-email"),
                            ("个性签名", "profile-sign"),
                        ]
                        .into_iter()
                        .map(|(name, key)| {
                            row().child(label(name)).child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .child(self.dialog_input(key, cx)),
                            )
                        }),
                    )
                    .child(
                        row()
                            .my(px(10.))
                            .justify_end()
                            .child(
                                ui::button(
                                    "cancel-profile",
                                    t("取消"),
                                    ui::ButtonVariant::Default,
                                    ui::ButtonSize::Medium,
                                    busy,
                                    false,
                                )
                                .on_click(cx.listener(|app, _, _, cx| app.cancel_profile(cx))),
                            )
                            .child(
                                ui::button(
                                    "save-profile",
                                    t("保存"),
                                    ui::ButtonVariant::Primary,
                                    ui::ButtonSize::Medium,
                                    busy,
                                    busy,
                                )
                                .on_click(cx.listener(|app, _, _, cx| app.save_profile(cx))),
                            ),
                    ),
            )
            .into_any_element()
    }
}
