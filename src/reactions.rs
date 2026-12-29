//! Chat bubble actions and the shared composer/reaction face picker.
use super::*;
use ui::emoji;

impl ImKitApp {
    pub(super) fn react(&mut self, id: String, index: u32, cx: &mut Context<Self>) {
        let Some(row) = self.store.messages.get(&id) else {
            return;
        };
        let add = !row
            .quick_comments
            .contains(&(self.store.account().to_owned(), index.into()));
        self.apply_message_action(id, store::MessageAction::React { index, add }, cx);
    }

    pub(super) fn face_picker(
        &self,
        message: Option<&str>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let message = message.map(str::to_owned);
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .children(emoji::faces().chunks(9).enumerate().map(|(row, faces)| {
                div()
                    .flex()
                    .gap(px(14.))
                    .children(faces.iter().enumerate().map(|(col, face)| {
                        let index = face.index;
                        let key = if message.is_some() {
                            format!("react-{index}")
                        } else {
                            format!("emoji-{}", row * 9 + col)
                        };
                        let enabled = message
                            .as_ref()
                            .is_none_or(|id| !self.store.messages.reacting(id, index));
                        let message = message.clone();
                        div()
                            .id(("face", index))
                            .action(key, face.token, enabled)
                            .size(px(30.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.))
                            .when(!enabled, |s| s.opacity(0.45).cursor_not_allowed())
                            .when(enabled, |s| {
                                s.cursor_pointer()
                                    .hover(|s| s.bg(rgba(0x0000000d)))
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        app.chat_popup = None;
                                        if let Some(id) = &message {
                                            app.react(id.clone(), index, cx);
                                        } else {
                                            use gpui::EntityInputHandler;
                                            app.text_inputs["message-composer"].clone().update(
                                                cx,
                                                |editor, cx| {
                                                    window.focus(&editor.focus_handle());
                                                    editor.replace_text_in_range(
                                                        None, face.token, window, cx,
                                                    );
                                                },
                                            );
                                        }
                                        cx.notify();
                                    }))
                            })
                            .child(face.icon(23.))
                    }))
            }))
    }

    pub(super) fn hover_actions(
        &self,
        message: &ChatMessage,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let audio = message.source.message_type == nim::MessageType::Audio;
        let buttons = [
            ("hover-react", t("快捷评论"), "icon-biaoqing.png", 18.),
            ("hover-reply", t("回复"), "icon-huifu.png", 15.),
            ("hover-forward", t("转发"), "icon-zhuanfa.png", 15.),
            ("hover-more", t("更多"), "icon-More.png", 18.),
        ];
        div()
            .id("hover-actions")
            .action("hover-actions", t("消息操作"), true)
            .absolute()
            .top(px(-36.))
            .h(px(36.))
            .w(px(if audio { 98. } else { 128. }))
            .when(message.is_self, |v| v.right_0())
            .when(!message.is_self, |v| v.left_0())
            .flex()
            .items_center()
            .gap(px(4.))
            .p(px(5.))
            .bg(rgb(PANEL))
            .rounded(px(8.))
            .shadow(vec![
                gpui::BoxShadow {
                    color: rgba(0x191f2514).into(),
                    offset: Default::default(),
                    blur_radius: px(0.),
                    spread_radius: px(1.),
                },
                gpui::BoxShadow {
                    color: rgba(0x191f2514).into(),
                    offset: gpui::point(px(0.), px(2.)),
                    blur_radius: px(10.),
                    spread_radius: px(0.),
                },
            ])
            .on_mouse_move(|_, _, cx| cx.stop_propagation())
            .children(
                buttons
                    .into_iter()
                    .filter(|(key, ..)| !audio || *key != "hover-forward")
                    .map(|(key, label, image, size)| {
                        let id = message.id.clone();
                        ui::components::icon_button_image(
                            key,
                            electron_image_source(image),
                            size,
                            false,
                        )
                        .action(key, label, true)
                        .size(px(26.))
                        .flex_shrink_0()
                        .rounded(px(6.))
                        .on_click(cx.listener(
                            move |app, event: &gpui::ClickEvent, _, cx| {
                                cx.stop_propagation();
                                app.hovered_message = None;
                                match key {
                                    "hover-react" => app.popup(
                                        ChatPopup::Reaction(id.clone()),
                                        event.position(),
                                        cx,
                                    ),
                                    "hover-reply" => app.reply_to_message(id.clone(), cx),
                                    "hover-forward" => app.forward_message(id.clone(), cx),
                                    _ => app.popup(
                                        ChatPopup::Message(id.clone()),
                                        event.position(),
                                        cx,
                                    ),
                                }
                                cx.notify();
                            },
                        ))
                    }),
            )
    }

    pub(super) fn reaction_row(
        &self,
        m: &ChatMessage,
        row: usize,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = m.id.clone();
        let selecting = self.store.messages.selecting();
        let chip = |key: gpui::ElementId| {
            div()
                .id(key)
                .flex()
                .items_center()
                .justify_center()
                .h(px(28.))
                .min_w(px(28.))
                .rounded(px(14.))
                .border_1()
                .border_color(rgba(0x191f2514))
                .bg(rgb(PANEL))
        };
        div()
            .mt(px(10.))
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(6.))
            .when(!selecting, |v| {
                v.child(
                    chip(("add-reaction", row).into())
                        .action(format!("add-reaction-{row}"), t("快捷评论"), true)
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(0xeef5ff)))
                        .child(electron_img("quick-comment.png").size(px(23.)))
                        .on_click(cx.listener(move |app, event: &gpui::ClickEvent, _, cx| {
                            cx.stop_propagation();
                            app.popup(ChatPopup::Reaction(id.clone()), event.position(), cx);
                        })),
                )
            })
            .children(m.reactions(self.store.account()).into_iter().filter_map(
                |(index, summary)| {
                    let index = u32::try_from(index).ok()?;
                    // Old Rune builds wrote thumbs-up under zero. Keep the old index
                    // for removal, but all newly picked thumbs-up use Electron's 45.
                    let face = emoji::face(if index == 0 { emoji::LIKE } else { index })?;
                    let id = m.id.clone();
                    let busy = self.store.messages.reacting(&id, index);
                    let enabled = !selecting && !busy;
                    let label = format!(
                        "{} {}{}",
                        face.token,
                        summary.count,
                        if summary.mine { t(" 已参与") } else { "" }
                    );
                    Some(
                        chip(("reaction", index).into())
                            .action(format!("reaction-{row}-{index}"), label, enabled)
                            .gap(px(4.))
                            .pl(px(7.))
                            .pr(px(9.))
                            .text_size(px(13.))
                            .text_color(rgb(0x666666))
                            .when(m.is_self, |s| {
                                s.bg(rgb(0xeef5ff)).border_color(rgba(0x337eff2e))
                            })
                            .when(summary.mine, |s| {
                                s.bg(rgba(0x337eff14)).border_color(rgba(0x337eff48))
                            })
                            .when(busy, |s| s.opacity(0.55))
                            .when(enabled, |s| {
                                s.cursor_pointer()
                                    .hover(|v| {
                                        v.bg(rgba(0x337eff14)).border_color(rgba(0x337eff48))
                                    })
                                    .on_click(cx.listener(move |app, _, _, cx| {
                                        cx.stop_propagation();
                                        app.react(id.clone(), index, cx);
                                    }))
                            })
                            .child(face.icon(22.))
                            .child(summary.count.to_string()),
                    )
                },
            ))
    }
}
