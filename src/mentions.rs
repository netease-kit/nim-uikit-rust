//! An in-window member picker. GPUI's editor retains focus, IME, undo and selection.
use super::*;
use gpui::EntityInputHandler;

#[derive(Default)]
pub(super) struct Picker {
    range: std::ops::Range<usize>,
    query: String,
    index: usize,
    scroll: gpui::ScrollHandle,
}

impl ImKitApp {
    pub(super) fn load_roster(&mut self, cx: &mut Context<Self>) {
        let Some(chat) = self.store.messages.selected().map(str::to_owned) else {
            return;
        };
        let Some((kind, team)) = parse_conversation_id(&chat) else {
            return;
        };
        if kind == nim::ConversationType::P2P || !self.sdk_initialized {
            return;
        }
        let kind = if kind == nim::ConversationType::SuperTeam {
            nim::TeamType::Super
        } else {
            nim::TeamType::Normal
        };
        let revision = self.store.messages.begin_roster();
        let team = team.to_owned();
        self.run_request(
            cx,
            async move { sdk::group_members(&team, kind).await },
            move |app, result, _| {
                if let Ok(items) = result {
                    app.store.messages.set_roster(&chat, revision, items);
                }
            },
        );
    }
    pub(super) fn update_picker(&mut self, cx: &Context<Self>) {
        let previous = self.mention_picker.take();
        if self.page != Page::Conversations || self.store.chat_team().is_none() {
            return;
        }
        let editor = self.text_inputs["message-composer"].read(cx);
        if editor.is_composing() {
            self.mention_picker = previous;
            return;
        }
        let Some(end) = editor.caret() else { return };
        let prefix = &editor.value()[..end];
        let Some(start) = prefix.rfind('@') else {
            return;
        };
        let query = &prefix[start + 1..];
        if (!query.is_empty() && previous.as_ref().is_none_or(|p| p.range.start != start))
            || query.contains(char::is_whitespace)
            || query.len() > 120
        {
            return;
        }
        if let Some(old) = previous
            && old.range == (start..end)
            && old.query == query
        {
            self.mention_picker = Some(old);
            return;
        }
        self.mention_picker = Some(Picker {
            range: start..end,
            query: query.into(),
            ..Default::default()
        });
    }

    pub(super) fn step_mention(&mut self, step: isize, cx: &mut Context<Self>) {
        let Some(picker) = self.mention_picker.as_mut() else {
            return;
        };
        let len = self
            .store
            .mention_candidates_with_label(&picker.query, t("所有人"))
            .len();
        if len != 0 {
            picker.index = (picker.index as isize + step).rem_euclid(len as isize) as usize;
            picker.scroll.scroll_to_item(picker.index);
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn delete_mention(
        &mut self,
        _: &ui::text_input::Backspace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = self.text_inputs["message-composer"].clone();
        let editor = input.read(cx);
        let range = editor
            .caret()
            .and_then(|pos| self.store.messages.mention_before(pos));
        if let Some(range) = range
            && !editor.is_composing()
            && editor.value() == self.store.messages.draft()
        {
            input.update(cx, |editor, cx| {
                let replace = editor.range_to_utf16(&range);
                editor.replace_text_in_range(Some(replace), "", window, cx);
                self.store.messages.set_draft(editor.value().to_owned());
            });
            cx.stop_propagation();
            cx.notify();
        } else {
            cx.propagate();
        }
    }

    pub(super) fn pick_mention(
        &mut self,
        index: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(picker) = self.mention_picker.take() else {
            return;
        };
        cx.notify();
        let items = self
            .store
            .mention_candidates_with_label(&picker.query, t("所有人"));
        let Some((account, name)) = items.get(index.unwrap_or(picker.index)) else {
            return;
        };
        let range = picker.range;
        let input = self.text_inputs["message-composer"].clone();
        let editor = input.read(cx);
        if editor.caret() != Some(range.end)
            || editor.value().get(range.clone()) != Some(&format!("@{}", picker.query))
        {
            return;
        }
        let name = if account == "ait_all" {
            name.as_str()
        } else {
            self.store.mention_name(account).unwrap_or(account)
        };
        let token = format!("@{name}");
        let pos = range.start;
        let text = input.update(cx, |editor, cx| {
            let replace = editor.range_to_utf16(&range);
            window.focus(&editor.focus_handle());
            editor.replace_text_in_range(Some(replace), &format!("{token} "), window, cx);
            editor.value().to_owned()
        });
        self.store.messages.set_draft(text);
        self.store
            .messages
            .mark_mention(account.clone(), pos..pos + token.len());
    }
    pub(super) fn mention_menu(&self, cx: &Context<Self>) -> AnyElement {
        let Some(picker) = self.mention_picker.as_ref() else {
            return div().into_any_element();
        };
        let items = self
            .store
            .mention_candidates_with_label(&picker.query, t("所有人"));
        div()
            .id("mention-picker")
            .absolute()
            .bottom(gpui::relative(1.))
            .left(px(24.))
            .occlude()
            .w(px(300.))
            .max_w_full()
            .max_h(px(220.))
            .overflow_y_scroll()
            .track_scroll(&picker.scroll)
            .rounded(px(8.))
            .shadow_lg()
            .bg(rgb(PANEL))
            .py(px(4.))
            .text_size(px(14.))
            .on_mouse_down_out(cx.listener(|app, _, _, cx| {
                app.mention_picker = None;
                cx.notify();
            }))
            .when(items.is_empty(), |v| {
                v.child(
                    div()
                        .p(px(12.))
                        .text_color(rgb(SUBTEXT))
                        .child(t("未找到群成员")),
                )
            })
            .children(items.into_iter().enumerate().map(|(i, (id, name))| {
                div()
                    .id(("mention", i))
                    .action(format!("mention-{i}"), name.clone(), true)
                    .flex()
                    .gap(px(10.))
                    .items_center()
                    .px(px(12.))
                    .h(px(42.))
                    .cursor_pointer()
                    .when(i == picker.index, |v| v.bg(rgb(0xe7f2fc)))
                    .hover(|v| v.bg(rgb(0xf1f5f8)))
                    .child(self.user_avatar(&id, &name, 28.))
                    .child(div().flex_1().truncate().child(name))
                    .on_click(
                        cx.listener(move |app, _, window, cx| {
                            app.pick_mention(Some(i), window, cx)
                        }),
                    )
            }))
            .into_any_element()
    }
}

pub fn rich_text(m: &ChatMessage, interactive: bool) -> AnyElement {
    let marked = store::mentions(&m.source);
    if marked.is_empty() || m.source.text != m.text {
        return ui::emoji::rich_message(&m.text, interactive, 0);
    }
    let mut parts = Vec::new();
    let mut pos = 0;
    for mention in marked {
        if mention.range.start > pos {
            parts.push(ui::emoji::rich_message(
                &m.text[pos..mention.range.start],
                interactive,
                pos,
            ));
        }
        pos = mention.range.end;
        parts.push(
            div()
                .text_color(rgb(0x1861df))
                .child(m.text[mention.range].to_owned())
                .into_any_element(),
        );
    }
    if pos < m.text.len() {
        parts.push(ui::emoji::rich_message(&m.text[pos..], interactive, pos));
    }
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .max_w_full()
        .children(parts)
        .into_any_element()
}
