//! The store owns the media and transfer. The view owns the platform player,
//! its paint attachment, and a bounded-lifetime progress/animation task.
use super::*;
#[cfg(target_os = "macos")]
use std::rc::Rc;

#[derive(Default)]
pub(super) struct Controller {
    #[cfg(target_os = "macos")]
    player: Option<Rc<native::Player>>,
    #[cfg(target_os = "macos")]
    lifetime: Rc<()>,
    task: Option<gpui::Task<()>>,
    frame: usize,
}

pub fn audio_seconds(ms: u32) -> u32 {
    (ms.saturating_add(500) / 1000).max(1)
}

impl ImKitApp {
    pub(super) fn stop_playback(&mut self) {
        self.playback = Controller::default();
        self.store.playback = None;
        self.preview_message_id = None;
    }

    pub(super) fn present_attachment(
        &mut self,
        key: String,
        chat_id: Option<String>,
        attachment: AttachmentPreview,
        cx: &mut Context<Self>,
    ) {
        if attachment.resource().is_none() {
            self.show_toast(ToastKind::Info, t("附件还没有可用的资源地址"), cx);
            return;
        }
        let toggle = self.store.playback.as_ref().is_some_and(|s| s.id() == key);
        self.stop_playback();
        if toggle {
            self.close_preview(cx);
            return;
        }
        self.preview_message_id = chat_id;
        self.photo_zoom = Default::default();
        #[cfg(target_os = "macos")]
        if matches!(attachment.kind.as_str(), "视频" | "音频") {
            let audio = attachment.kind == "音频";
            self.play(key, attachment.clone(), cx);
            if audio {
                return;
            }
        }
        self.preview_attachment = Some(attachment);
        cx.notify();
    }

    #[cfg(target_os = "macos")]
    fn play(&mut self, id: String, attachment: AttachmentPreview, cx: &mut Context<Self>) {
        let video = attachment.kind == "视频";
        let (state, request) = store::Playback::begin(id, attachment);
        self.store.playback = Some(state);
        let weak = self.session_handle(cx);
        let lifetime = Rc::downgrade(&self.playback.lifetime);
        self.playback.task = Some(cx.spawn(async move |_, cx| {
            let work = smol::unblock(move || {
                let file = request.prepare()?;
                native::media_info(&file.path, None)
                    .filter(|(_, (w, h))| video == (*w > 0 && *h > 0))
                    .ok_or(t("当前系统无法解码此媒体，请下载后播放"))?;
                Ok::<_, String>(file)
            });
            futures_util::pin_mut!(work);
            let mut ticks = 0;
            loop {
                let wait = smol::Timer::after(Duration::from_millis(300));
                if let futures_util::future::Either::Left((result, _)) =
                    futures_util::future::select(&mut work, wait).await
                {
                    if lifetime.upgrade().is_none() {
                        return;
                    }
                    let mut success = false;
                    weak.update(cx, |app, cx| {
                        let Some(s) = app.store.playback.as_mut() else {
                            return;
                        };
                        let result = result.and_then(|file| {
                            // GPUI virtual window tests never play audio or instantiate an NSView.
                            if !cfg!(test) {
                                let player = native::Player::start(&file.path, s.video())
                                    .ok_or(t("无法创建播放器"))?;
                                app.playback.player = Some(Rc::new(player));
                            }
                            s.file = Some(file);
                            Ok(())
                        });
                        if let Err(e) = result {
                            app.store.playback = None;
                            if !video {
                                app.preview_message_id = None;
                            }
                            app.show_toast(ToastKind::Error, e, cx);
                        } else {
                            success = true;
                        }
                        cx.notify();
                    });
                    if !success {
                        return;
                    }
                    break;
                }
                weak.update(cx, |_, cx| cx.notify());
            }
            loop {
                smol::Timer::after(Duration::from_millis(300)).await;
                if lifetime.upgrade().is_none() {
                    return;
                }
                ticks += 1;
                let mut done = true;
                weak.update(cx, |app, cx| {
                    let Some(s) = app.store.playback.as_ref() else {
                        return;
                    };
                    let status = app.playback.player.as_ref().map_or(1, |p| p.status());
                    if status < 0 || (status == 0 && ticks > 50) || (status == 2 && !s.video()) {
                        app.playback.player = None;
                        app.store.playback = None;
                        if !video {
                            app.preview_message_id = None;
                        }
                        if status != 2 {
                            app.show_toast(ToastKind::Error, t("无法播放此媒体"), cx);
                        }
                        cx.notify();
                    } else {
                        done = false;
                        if !s.video() {
                            app.playback.frame = (app.playback.frame + 1) % 3;
                            cx.notify();
                        }
                    }
                });
                if done {
                    break;
                }
            }
        }));
        cx.notify();
    }

    pub(super) fn audio_bubble(
        &self,
        id: &str,
        a: &AttachmentPreview,
        outgoing: bool,
    ) -> impl IntoElement + use<> {
        let seconds = audio_seconds(a.duration_ms);
        let active = self.store.playback.as_ref().filter(|s| s.id() == id);
        let icon = if active.is_some_and(|s| s.file.is_some()) {
            ["icon-yuyin1.png", "icon-yuyin2.png", "icon-yuyin3.png"][self.playback.frame]
        } else {
            "icon-yuyin3.png"
        };
        let label = if active.is_some_and(|s| s.file.is_none()) {
            "…".to_owned()
        } else {
            format!("{seconds}s")
        };
        div()
            .flex()
            .items_center()
            .justify_end()
            .h(px(24.))
            .w(px((50. + 8. * (seconds - 1) as f32).min(180.)))
            .when(!outgoing, |s| s.flex_row_reverse())
            .child(
                div()
                    .mx(px(10.))
                    .text_size(px(14.))
                    .line_height(px(24.))
                    .child(label),
            )
            .child(electron_img(icon).size(px(24.)).flex_shrink_0())
    }

    pub(super) fn video_bubble(&self, a: &AttachmentPreview) -> impl IntoElement + use<> {
        let width = if a.width == 0 || a.height == 0 {
            200.
        } else {
            (200. * a.width as f32 / a.height as f32).clamp(80., 300.)
        };
        div()
            .relative()
            .w(px(width))
            .max_w_full()
            .h(px(200.))
            .bg(rgb(0x24272b))
            .rounded(px(8.))
            .overflow_hidden()
            .child(ui::media::VideoCover {
                local: a.path.clone(),
                url: a.url.clone(),
            })
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .size(px(48.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(rgba(0x00000088))
                            .text_size(px(22.))
                            .text_color(rgb(0xffffff))
                            .child("▶"),
                    ),
            )
    }

    #[cfg(target_os = "macos")]
    pub(super) fn video_panel(&self, cx: &Context<Self>) -> AnyElement {
        let player = self.playback.player.as_ref().map(Rc::downgrade);
        let label = match &self.store.playback {
            Some(state) if state.file.is_none() => {
                state.percent().map_or(t("正在准备视频…").to_owned(), |p| {
                    tr_format!("正在加载视频 {p}%", "Loading video {p}%")
                })
            }
            None => t("播放失败，可下载后查看").into(),
            _ => String::new(),
        };
        ui::modal_backdrop("video-overlay")
            .bg(rgba(0x00000040))
            .occlude()
            .on_click(cx.listener(|app, _, _, cx| app.close_preview(cx)))
            .child(
                ui::modal_panel()
                    .id("video-panel")
                    .action("video-panel", t("视频播放"), true)
                    .w(px(800.))
                    .h(px(600.))
                    .max_w(gpui::relative(0.96))
                    .max_h(gpui::relative(0.96))
                    .p(px(16.))
                    .gap(px(12.))
                    .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(div().flex_1().child(t("视频播放")))
                            .child(
                                ui::button(
                                    "preview-download",
                                    t("下载"),
                                    ui::ButtonVariant::Text,
                                    ui::ButtonSize::Small,
                                    false,
                                    false,
                                )
                                .on_click(cx.listener(|app, _, _, cx| app.save_preview(cx))),
                            )
                            .child(
                                ui::components::icon_button_image(
                                    "close-preview",
                                    electron_image_source("icon-guanbi.png"),
                                    16.,
                                    false,
                                )
                                .action("close-preview", t("关闭"), true)
                                .on_click(cx.listener(|app, _, _, cx| app.close_preview(cx))),
                            ),
                    )
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h(px(0.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(rgb(0x000000))
                            .text_color(rgb(PANEL))
                            .child(label)
                            .child(
                                gpui::canvas(
                                    |_, _, _| (),
                                    move |bounds, _, window, _| {
                                        if let Some(view) =
                                            player.as_ref().and_then(|p| p.upgrade())
                                        {
                                            view.place(window, bounds);
                                        }
                                    },
                                )
                                .absolute()
                                .inset_0(),
                            ),
                    ),
            )
            .into_any_element()
    }
}

pub fn save_name(input: &str) -> String {
    let name = input
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches('.');
    if name.is_empty() || name.chars().any(char::is_control) {
        "nim-attachment".into()
    } else {
        name.to_owned()
    }
}

impl ImKitApp {
    pub(super) fn photo_panel(&self, item: &AttachmentPreview, cx: &Context<Self>) -> AnyElement {
        let (panel, width, height) = self.photo_zoom.dimensions(item.width, item.height);
        let control = |key: &'static str, label: &'static str, enabled: bool| {
            div()
                .id(key)
                .action(key, label, enabled)
                .size(px(40.))
                .flex_shrink_0()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(20.))
                .text_color(rgb(0))
                .when(enabled, |c| {
                    c.cursor_pointer()
                        .hover(|c| c.bg(rgba(0xdddadaa6)))
                        .active(|c| c.bg(rgba(0xccccccdd)))
                })
                .when(!enabled, |c| {
                    c.opacity(0.35).cursor(CursorStyle::OperationNotAllowed)
                })
        };
        let zoom = |key, label, glyph: &'static str, step| {
            let enabled = self.photo_zoom.can_adjust(step);
            control(key, label, enabled)
                .child(glyph)
                .on_click(cx.listener(move |app, _, _, cx| {
                    cx.stop_propagation();
                    if enabled {
                        app.photo_zoom.adjust(step);
                        cx.notify();
                    }
                }))
        };
        let controls = div()
            .flex()
            .justify_center()
            .gap(px(10.))
            .flex_shrink_0()
            .child(zoom("photo-zoom-out", t("缩小"), "−", -1))
            .child(zoom("photo-zoom-in", t("放大"), "＋", 1))
            .child(
                control("preview-download", t("下载图片"), true)
                    .child(electron_img("icon-down-arrow.png").size(px(20.)))
                    .on_click(cx.listener(|app, _, _, cx| {
                        cx.stop_propagation();
                        app.save_preview(cx);
                    })),
            );
        let image = div()
            .id("preview-photo")
            .action("preview-photo", t("原图"), true)
            .w(px(width))
            .h(px(height))
            .flex_shrink_0()
            .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
            .child(ui::media::Photo {
                local: item.path.clone(),
                url: item.url.clone(),
                large: true,
            });
        // Give an enlarged image a positive scroll extent on both axes. Center
        // small images inside that extent so the top-left corner stays reachable.
        let viewport = div()
            .id("photo-scroll")
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .overflow_scroll()
            .child(
                div()
                    .w(px(width))
                    .h(px(height))
                    .min_w_full()
                    .min_h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(image),
            );
        ui::modal_backdrop("photo-overlay")
            .occlude()
            .bg(rgba(0))
            .items_start()
            .pt(px(80.))
            .on_click(cx.listener(|app, _, _, cx| app.close_preview(cx)))
            .child(
                ui::modal_panel()
                    .id("photo-panel")
                    .action("photo-panel", t("图片预览"), true)
                    .relative()
                    .w(px(panel))
                    .h(px(640.))
                    .max_w(gpui::relative(0.90))
                    .max_h_full()
                    .rounded(px(8.))
                    .border_0()
                    .px(px(20.))
                    .pt(px(20.))
                    .pb(px(10.))
                    .gap(px(10.))
                    .child(viewport)
                    .child(controls)
                    .child(
                        control("close-preview", t("关闭"), true)
                            .absolute()
                            .top(px(10.))
                            .right(px(10.))
                            .text_size(px(24.))
                            .child("×")
                            .on_click(cx.listener(|app, _, _, cx| {
                                cx.stop_propagation();
                                app.close_preview(cx)
                            })),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn audio_duration_and_download_names() {
        assert_eq!(
            [0, 499, 1499, 1500, 60000].map(audio_seconds),
            [1, 1, 1, 2, 60]
        );
        assert_eq!(save_name("../folder/图片.png"), "图片.png");
        assert_eq!(save_name(r"C:\files\report.pdf"), "report.pdf");
        for name in ["..", "/", " x\0b ", "..\\.."] {
            assert_eq!(save_name(name), "nim-attachment");
        }
    }
}
