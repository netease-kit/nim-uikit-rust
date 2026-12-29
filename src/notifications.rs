use super::*;

impl ImKitApp {
    #[cfg(target_os = "macos")]
    fn notification_preference(&self) -> PathBuf {
        sdk::account_file(
            &sdk::data_dir(),
            &self.app_key,
            self.store.account(),
            "desktop",
        )
        .with_extension("enabled")
    }

    #[cfg(target_os = "macos")]
    fn set_notifications(&mut self, on: bool, cx: &mut Context<Self>) {
        self.store.notifications.set(on);
        if !on {
            native::clear_notifications();
        }
        if cfg!(test) {
            return;
        }
        let path = self.notification_preference();
        let result = if on {
            std::fs::write(&path, b"1")
        } else {
            std::fs::remove_file(&path).or_else(|e| {
                if e.kind() == std::io::ErrorKind::NotFound {
                    Ok(())
                } else {
                    Err(e)
                }
            })
        };
        if result.is_err() {
            self.show_toast(ToastKind::Error, t("桌面通知偏好未能保存"), cx);
        }
    }

    pub(super) fn authorize_notifications(&mut self, prompt: bool, cx: &mut Context<Self>) {
        #[cfg(target_os = "macos")]
        {
            if prompt && self.store.notifications.enabled() {
                self.set_notifications(false, cx);
                cx.notify();
                return;
            }
            if !prompt && (cfg!(test) || !self.notification_preference().is_file()) {
                return;
            }
            if !self.store.notifications.request() {
                return;
            }
            self.run_request(cx, native::allowed(prompt), move |app, allowed, cx| {
                if prompt {
                    app.set_notifications(allowed, cx);
                    if !allowed {
                        app.show_toast(
                            ToastKind::Info,
                            t("请在 macOS 系统设置的「通知」中允许 NIM IM UIKit 发送通知"),
                            cx,
                        );
                    }
                } else {
                    app.store.notifications.set(allowed);
                }
            });
            cx.notify();
        }
        #[cfg(not(target_os = "macos"))]
        let _ = (prompt, cx);
    }

    pub(super) fn observe_notifications(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.window_active = window.is_window_active();
        cx.observe_window_activation(window, |app, window, cx| {
            app.window_active = window.is_window_active();
            if !app.window_active {
                app.resize_origin = None;
                cx.notify();
            }
            if app.window_active
                && app.page == Page::Conversations
                && app.near_latest()
                && !app.jumped
                && !app.store.messages.selecting()
            {
                if app.unread_below {
                    app.read_to_latest(cx);
                } else {
                    app.acknowledge_messages(cx);
                }
            }
        })
        .detach();
        #[cfg(target_os = "macos")]
        {
            let clicks = native::install_notifications();
            cx.spawn(async move |app, cx| {
                while let Ok(key) = clicks.recv().await {
                    if app.update(cx, |app, cx| app.open_notice(key, cx)).is_err() {
                        break;
                    }
                }
            })
            .detach();
        }
    }

    pub(super) fn open_notice(&mut self, key: u64, cx: &mut Context<Self>) {
        let Some((id, topic)) = self.store.notifications.take_route(key) else {
            return;
        };
        if self.page == Page::Login
            || topic
                .as_ref()
                .is_some_and(|t| self.store.messages.topics.was_removed(&id, &t.topic_id))
        {
            return;
        }
        if self.card.visible() {
            self.save_card_alias(cx);
            self.dismiss_card(cx);
        }
        if self.search_open {
            self.close_search(cx);
        }
        self.topic.dialog = None;
        if self.robot.open {
            self.robot = Default::default();
            self.set_text_input_value("robot-name", "", cx);
        }
        self.close_preview(cx);
        self.transcripts.clear();
        self.transcript_revision += 1;
        self.confirm_action = None;
        self.close_forward_modal(cx);
        self.settings_modal_open = false;
        self.settings_menu_open = false;
        self.add_friend_modal_open = false;
        self.create_team_modal_open = false;
        self.join_team_modal_open = false;
        self.add_menu_open = false;
        self.page = Page::Conversations;
        self.active_tab = MainTab::Conversations;
        self.select_conversation(id, cx);
        let Some(reference) = topic.filter(|_| self.store.messages.topic_index()) else {
            return;
        };
        if self
            .store
            .messages
            .topic_list()
            .is_some_and(|i| i.get(&reference.topic_id).is_some())
        {
            self.open_topic(Some(&reference.topic_id), cx);
        } else if self.sdk_initialized {
            // A notice can point past the first page. Do not change selection
            // if the user has navigated in the meantime.
            let revision = self.store.messages.revision();
            self.run_request(
                cx,
                async move {
                    let result = store::TopicStore::resolve(&reference).await;
                    (reference, result)
                },
                move |app, (reference, result), cx| {
                    if app.page != Page::Conversations
                        || app.store.messages.revision() != revision
                        || !app.store.messages.topic_index()
                    {
                        return;
                    }
                    let id = &reference.topic_id;
                    if let Ok(t) = result
                        && t.conversation_id == reference.conversation_id
                        && t.topic_id == *id
                    {
                        app.store.messages.upsert_topic(t);
                    }
                    if app
                        .store
                        .messages
                        .topic_list()
                        .is_some_and(|i| i.get(id).is_some())
                    {
                        app.open_topic(Some(id), cx);
                    } else {
                        app.show_toast(ToastKind::Info, t("无法打开该子会话"), cx);
                    }
                },
            );
        }
    }

    pub(super) fn notify_incoming(&mut self, event: &store::events::Event, cx: &mut Context<Self>) {
        #[cfg(target_os = "macos")]
        if let store::events::Event::Message(event) = event
            && let nim::MessageEvent::ReceiveMessages(batch) = event.as_ref()
            && let Some(notice) = self.store.desktop_notice_in(
                batch,
                self.window_active && self.page == Page::Conversations,
                self.desktop.language,
            )
        {
            let key = notice.key;
            self.run_request(
                cx,
                native::post(key, notice.title, notice.body),
                move |app, ok, cx| {
                    if !ok && app.store.notifications.take_target(key).is_some() {
                        app.show_toast(ToastKind::Error, t("无法发送系统通知，请检查通知权限"), cx);
                    }
                },
            );
        }
        #[cfg(not(target_os = "macos"))]
        let _ = (event, cx);
    }
}
