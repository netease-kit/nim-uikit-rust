//! Robot cards edit only an ephemeral form. Keep config data out of accessibility,
//! status strings, logs and the contacts cache.
use super::*;
use store::{Robot, RobotStore};

#[derive(Default)]
pub(super) struct Form {
    pub(super) open: bool,
    id: Option<String>,
    name: String,
    avatar: Option<PathBuf>,
    busy: bool,
    invalid: bool,
    prompt: Option<Prompt>,
}
impl Form {
    pub(super) fn editing(&self) -> bool {
        self.open && self.prompt.is_none()
    }
}
enum Prompt {
    Delete,
    Refresh,
    Config(String),
}

impl ImKitApp {
    pub(super) fn load_robots(&mut self, cx: &mut Context<Self>) {
        if !self.sdk_initialized {
            return;
        }
        let revision = self.store.robots.begin();
        self.run_request(cx, RobotStore::list(), move |app, result, cx| {
            if app.store.robots.finish(revision, result.ok())
                && let Some(chat) = app.store.messages.selected().map(str::to_owned)
                && !app.store.messages.topic_mode()
                && app.store.robots.for_chat(&chat).is_some()
            {
                app.select_conversation(chat, cx);
            }
        });
    }
    pub(super) fn robot_name_changed(&mut self, name: String, cx: &mut Context<Self>) {
        if self.robot.name != name {
            self.robot.name = name;
            self.robot.invalid = false;
            cx.notify()
        }
    }
    pub(super) fn open_robot(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        if id.is_none() && self.store.robots.rows().len() >= 10 {
            self.show_toast(ToastKind::Info, t("机器人数量已达上限"), cx);
            return;
        }
        let name = if let Some(id) = &id {
            let Some(bot) = self.store.robots.get(id) else {
                return;
            };
            bot.name.clone()
        } else {
            String::new()
        };
        self.robot = Form {
            open: true,
            id,
            ..Default::default()
        };
        self.set_text_input_value("robot-name", name, cx);
        cx.notify();
    }
    pub(super) fn close_robot(&mut self, cx: &mut Context<Self>) {
        if self.robot.busy {
            return;
        }
        if self.robot.prompt.take().is_none() {
            self.robot = Form::default();
            self.set_text_input_value("robot-name", "", cx);
        }
        cx.notify();
    }
    fn select_robot_avatar(&mut self, cx: &mut Context<Self>) {
        if self.robot.busy {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .set_title(t("选择机器人头像"))
            .add_filter(t("图片"), &["png", "jpg", "jpeg", "gif", "webp"])
            .pick_file()
        else {
            return;
        };
        if image::image_dimensions(&path)
            .is_ok_and(|(w, h)| w > 0 && h > 0 && w <= 8192 && h <= 8192)
        {
            self.robot.avatar = Some(path);
            cx.notify();
        } else {
            self.show_toast(ToastKind::Info, t("请选择图片"), cx)
        }
    }
    pub(super) fn submit_robot(&mut self, cx: &mut Context<Self>) {
        if !self.robot.open || self.robot.busy || self.robot.prompt.is_some() {
            return;
        }
        let name = self.robot.name.trim().to_owned();
        if name.is_empty() {
            self.robot.invalid = true;
            cx.notify();
            return;
        }
        let original = if let Some(id) = &self.robot.id {
            let Some(row) = self.store.robots.get(id) else {
                return;
            };
            Some(row.clone())
        } else {
            None
        };
        let create = original.is_none();
        self.robot.busy = true;
        cx.notify();
        self.run_request(
            cx,
            RobotStore::save(original, name, self.robot.avatar.clone()),
            move |app, result, cx| {
                app.robot.busy = false;
                match result {
                    Ok(row) => {
                        let id = row.id.clone();
                        app.store.robots.update(row);
                        app.close_robot(cx);
                        if create {
                            app.open_robot(Some(id), cx)
                        }
                        app.show_toast(
                            ToastKind::Success,
                            if create {
                                t("创建机器人成功")
                            } else {
                                t("保存机器人成功")
                            },
                            cx,
                        );
                    }
                    Err(e) => app.show_toast(ToastKind::Error, e, cx),
                }
            },
        );
    }
    fn robot_action(&mut self, key: &str, cx: &mut Context<Self>) {
        if self.robot.busy {
            return;
        }
        let Some(bot) = self
            .robot
            .id
            .as_ref()
            .and_then(|id| self.store.robots.get(id))
            .cloned()
        else {
            return;
        };
        let id = bot.id;
        match key {
            "robot-chat" => {
                self.close_robot(cx);
                self.open_contact_chat(id, bot.name, cx);
            }
            "robot-delete" => self.robot.prompt = Some(Prompt::Delete),
            "robot-refresh" => self.robot.prompt = Some(Prompt::Refresh),
            "robot-config" => {
                self.robot.busy = true;
                self.run_request(
                    cx,
                    RobotStore::configuration(self.app_key.trim().to_owned(), id),
                    |app, result, cx| {
                        app.robot.busy = false;
                        match result {
                            Ok(value) => app.robot.prompt = Some(Prompt::Config(value)),
                            Err(e) => app.show_toast(ToastKind::Error, e, cx),
                        }
                    },
                )
            }
            "robot-confirm" => {
                let Some(prompt) = self.robot.prompt.take() else {
                    return;
                };
                if let Prompt::Config(value) = prompt {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(value));
                    self.show_toast(ToastKind::Success, t("复制成功"), cx);
                    return;
                }
                let delete = matches!(prompt, Prompt::Delete);
                let target = id.clone();
                self.robot.busy = true;
                self.run_request(
                    cx,
                    async move {
                        if delete {
                            RobotStore::delete(target).await
                        } else {
                            RobotStore::refresh_token(target).await
                        }
                    },
                    move |app, result, cx| {
                        app.robot.busy = false;
                        if let Err(e) = result {
                            app.show_toast(
                                ToastKind::Error,
                                tr_format!("操作失败（{}）", "Operation failed ({})", e.code),
                                cx,
                            );
                            return;
                        }
                        if delete {
                            app.store.robots.remove(&id);
                            let parent = p2p_conversation_id(app.store.account(), &id);
                            if app.store.messages.delete_conversations(&[parent]) {
                                app.close_deleted_chat(cx)
                            }
                            app.close_robot(cx);
                        }
                        app.show_toast(
                            ToastKind::Success,
                            if delete {
                                t("删除机器人成功")
                            } else {
                                t("刷新 Token 成功")
                            },
                            cx,
                        )
                    },
                )
            }
            _ => return,
        }
        cx.notify();
    }
    pub(super) fn robot_list(&self, cx: &Context<Self>) -> AnyElement {
        let bots = &self.store.robots;
        div()
            .flex()
            .flex_col()
            .when(bots.loading(), |v| {
                v.child(
                    div()
                        .p(px(20.))
                        .text_center()
                        .text_color(rgb(SUBTEXT))
                        .child(t("加载中…")),
                )
            })
            .when(bots.failed(), |v| {
                v.child(self.conversation_action_button(
                    "robot-retry",
                    t("获取机器人列表失败，点击重试").into(),
                    cx,
                    Self::load_robots,
                ))
            })
            .when(
                !bots.loading() && !bots.failed() && bots.rows().is_empty(),
                |v| {
                    v.child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .py(px(32.))
                            .gap(px(6.))
                            .text_size(px(14.))
                            .text_color(rgb(SUBTEXT))
                            .child(electron_img("empty.png").size(px(125.)))
                            .child(t("暂无机器人"))
                            .child(t("点击右上角创建机器人")),
                    )
                },
            )
            .children(bots.rows().iter().enumerate().map(|(i, r)| {
                let id = r.id.clone();
                div()
                    .id(gpui::SharedString::from(format!("robot-{id}")))
                    .action(format!("robot-{i}"), r.name.clone(), true)
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .px(px(20.))
                    .h(px(60.))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(0xf8f9fa)))
                    .child(avatar(&id, &r.name, r.avatar.as_deref(), 48.))
                    .child(div().text_size(px(14.)).truncate().child(r.name.clone()))
                    .on_click(
                        cx.listener(move |app, _, _, cx| app.open_robot(Some(id.clone()), cx)),
                    )
            }))
            .into_any_element()
    }
    pub(super) fn render_robot(&self, cx: &Context<Self>) -> AnyElement {
        let form = &self.robot;
        let busy = form.busy;
        let bot = form.id.as_deref().and_then(|id| self.store.robots.get(id));
        let create = bot.is_none();
        let size = if create { 48. } else { 84. };
        let cancel = ui::button(
            "robot-cancel",
            t("取消"),
            ui::ButtonVariant::Default,
            ui::ButtonSize::Medium,
            busy,
            false,
        )
        .on_click(cx.listener(|a, _, _, cx| a.close_robot(cx)));
        let panel = ui::modal_panel()
            .w(px(430.))
            .text_size(px(14.))
            .text_color(rgb(TEXT));
        let content =
            if let Some(prompt) = &form.prompt {
                let (title, text, label) = match prompt {
                    Prompt::Config(_) => (
                        t("机器人配置串"),
                        t("配置串包含敏感信息，请妥善保管。"),
                        t("复制完整配置"),
                    ),
                    Prompt::Refresh => (
                        t("刷新 Token"),
                        t("刷新后原 Token 将立即失效，是否继续？"),
                        t("确定"),
                    ),
                    Prompt::Delete => (t("删除机器人"), t("是否确认删除该机器人？"), t("确定")),
                };
                panel
                    .child(div().text_size(px(16.)).child(title))
                    .when(matches!(prompt, Prompt::Config(_)), |v| {
                        v.child(div().p(px(12.)).rounded(px(6.)).bg(rgb(PANEL_MUTED)).child(
                            format!("•••• | {} | ••••", form.id.as_deref().unwrap_or_default()),
                        ))
                    })
                    .child(text)
                    .child(div().flex().justify_end().gap(px(10.)).child(cancel).child(
                        self.button("robot-confirm", label, cx, |a, cx| {
                            a.robot_action("robot-confirm", cx)
                        }),
                    ))
            } else {
                let image = if let Some(path) = &form.avatar {
                    img(path.clone())
                        .size(px(size))
                        .object_fit(ObjectFit::Cover)
                        .rounded_full()
                        .into_any_element()
                } else if let Some(Robot {
                    id,
                    name,
                    avatar: url,
                }) = bot
                {
                    avatar(id, name, url.as_deref(), size).into_any_element()
                } else {
                    electron_img("bot.png").size(px(size)).into_any_element()
                };
                panel
                    .child(div().text_size(px(16.)).child(if create {
                        t("创建机器人")
                    } else {
                        t("机器人名片")
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(16.))
                            .when(create, |v| v.child(t("机器人头像")))
                            .child(
                                div()
                                    .id("robot-avatar")
                                    .action("robot-avatar", t("选择机器人头像"), !busy)
                                    .cursor_pointer()
                                    .child(image)
                                    .on_click(cx.listener(|a, _, _, cx| a.select_robot_avatar(cx))),
                            )
                            .when_some(bot, |v, b| {
                                v.child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .overflow_hidden()
                                        .child(b.name.clone())
                                        .child(
                                            div()
                                                .text_size(px(12.))
                                                .text_color(rgb(SUBTEXT))
                                                .child(tr_format!(
                                                    "机器人账号  {}",
                                                    "Robot account  {}",
                                                    b.id
                                                )),
                                        ),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(16.))
                            .child(t("机器人名称"))
                            .child(self.dialog_input("robot-name", cx)),
                    )
                    .when(form.invalid, |v| {
                        v.child(div().text_color(rgb(DANGER)).child(t("请输入机器人名称")))
                    })
                    .when(!create, |v| {
                        v.child(
                            div().flex().flex_col().children(
                                [
                                    ("robot-chat", t("发消息")),
                                    ("robot-config", t("查看配置串")),
                                    ("robot-refresh", t("刷新 Token")),
                                    ("robot-delete", t("删除机器人")),
                                ]
                                .into_iter()
                                .map(|(key, label)| {
                                    ui::components::list_item(key, false, 42.)
                                        .action(key, label, !busy)
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .px(px(10.))
                                        .when(key == "robot-delete", |s| s.text_color(rgb(DANGER)))
                                        .child(label)
                                        .child("›")
                                        .on_click(
                                            cx.listener(move |a, _, _, cx| a.robot_action(key, cx)),
                                        )
                                }),
                            ),
                        )
                    })
                    .child(
                        div().flex().justify_end().gap(px(10.)).child(cancel).child(
                            ui::button(
                                "robot-save",
                                if create { t("创建") } else { t("保存") },
                                ui::ButtonVariant::Primary,
                                ui::ButtonSize::Medium,
                                false,
                                busy,
                            )
                            .on_click(cx.listener(|a, _, _, cx| a.submit_robot(cx))),
                        ),
                    )
            };
        ui::modal_backdrop("robot-overlay")
            .occlude()
            .on_click(cx.listener(|a, _, _, cx| a.close_robot(cx)))
            .child(
                content
                    .id("robot-panel")
                    .occlude()
                    .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation())),
            )
            .into_any_element()
    }
}
