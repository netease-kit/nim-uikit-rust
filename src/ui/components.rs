//! Reusable Ant-style interaction primitives for the Rune UIKit.
//!
//! These functions deliberately return GPUI elements instead of hiding the
//! page action. A screen composes a primitive and attaches its own listener,
//! which keeps focus, hover and disabled behavior consistent without creating
//! a second event system in every page.

#![allow(dead_code)]

use gpui::{
    CursorStyle, Div, ElementId, ImageSource, Stateful, div, img, prelude::*, px, rgb, rgba,
};

use super::{
    COLOR_BLUE, COLOR_BLUE_HOVER, COLOR_BORDER, COLOR_DANGER, COLOR_PANEL, COLOR_PANEL_MUTED,
    COLOR_SUBTEXT, COLOR_TEXT,
};

pub fn dropdown_trigger(
    id: &'static str,
    label: impl Into<String>,
    open: bool,
    disabled: bool,
) -> Stateful<Div> {
    let interactive = !disabled;
    div()
        .id(id)
        .h(px(36.0))
        .min_w(px(120.0))
        .px(px(12.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(rgb(if open { COLOR_BLUE } else { COLOR_BORDER }))
        .bg(rgb(COLOR_PANEL))
        .text_color(rgb(if disabled { COLOR_SUBTEXT } else { COLOR_TEXT }))
        .cursor(if interactive {
            CursorStyle::PointingHand
        } else {
            CursorStyle::Arrow
        })
        .when(interactive, |item| {
            item.hover(|style| {
                style
                    .border_color(rgb(COLOR_BLUE))
                    .bg(rgb(COLOR_PANEL_MUTED))
            })
        })
        .when(disabled, |item| item.opacity(0.55))
        .child(label.into())
        .child(
            div()
                .text_size(px(16.0))
                .text_color(rgb(if disabled { COLOR_SUBTEXT } else { COLOR_TEXT }))
                .child(if open { "⌃" } else { "⌄" }),
        )
}

pub fn menu(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .min_w(px(160.0))
        .p(px(6.0))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(rgb(COLOR_BORDER))
        .bg(rgb(COLOR_PANEL))
        .shadow_lg()
}

fn menu_item_with_id(
    id: impl Into<ElementId>,
    label: impl Into<String>,
    disabled: bool,
) -> Stateful<Div> {
    let interactive = !disabled;
    let label = label.into();
    div()
        .id(id)
        .h(px(34.0))
        .px(px(10.0))
        .flex()
        .items_center()
        .rounded(px(6.0))
        .text_sm()
        .text_color(rgb(if disabled { COLOR_SUBTEXT } else { COLOR_TEXT }))
        .cursor(if interactive {
            CursorStyle::PointingHand
        } else {
            CursorStyle::Arrow
        })
        .when(interactive, |item| {
            item.hover(|style| style.bg(rgb(COLOR_PANEL_MUTED)))
        })
        .when(disabled, |item| item.opacity(0.55))
        .child(label)
}

pub fn menu_item(id: &'static str, label: impl Into<String>, disabled: bool) -> Stateful<Div> {
    let danger = id.contains("delete") || id.contains("danger");
    menu_item_with_id(id, label, disabled).text_color(rgb(if disabled {
        COLOR_SUBTEXT
    } else if danger {
        COLOR_DANGER
    } else {
        COLOR_TEXT
    }))
}

pub fn menu_item_index(
    id: (&'static str, usize),
    label: impl Into<String>,
    disabled: bool,
) -> Stateful<Div> {
    menu_item_with_id(id, label, disabled)
}

/// Menu row with a 16px check glyph matching Electron's action-icon scale.
pub fn menu_item_with_check(
    id: impl Into<ElementId>,
    label: impl Into<String>,
    checked: bool,
    disabled: bool,
) -> Stateful<Div> {
    let interactive = !disabled;
    let label = label.into();
    div()
        .id(id)
        .h(px(34.0))
        .px(px(10.0))
        .flex()
        .items_center()
        .gap(px(6.0))
        .rounded(px(6.0))
        .text_size(px(14.0))
        .text_color(rgb(if disabled { COLOR_SUBTEXT } else { COLOR_TEXT }))
        .cursor(if interactive {
            CursorStyle::PointingHand
        } else {
            CursorStyle::Arrow
        })
        .when(interactive, |item| {
            item.hover(|style| style.bg(rgb(COLOR_PANEL_MUTED)))
        })
        .when(disabled, |item| item.opacity(0.55))
        .child(
            div()
                .w(px(16.0))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(16.0))
                .text_color(rgb(COLOR_BLUE))
                .child(if checked { "✓" } else { "" }),
        )
        .child(label)
}

pub fn popconfirm_panel(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .w(px(320.0))
        .p(px(16.0))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(rgb(COLOR_BORDER))
        .bg(rgb(COLOR_PANEL))
        .shadow_lg()
}

pub fn radio(id: impl Into<ElementId>, label: impl Into<String>, checked: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.))
        .cursor_pointer()
        .text_size(px(14.))
        .text_color(rgb(0x333333))
        .hover(|s| s.text_color(rgb(COLOR_BLUE)))
        .child(
            div()
                .size(px(16.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .border_1()
                .border_color(rgb(if checked { COLOR_BLUE } else { 0xaaaaaa }))
                .when(checked, |dot| {
                    dot.child(div().size(px(10.)).rounded_full().bg(rgb(COLOR_BLUE)))
                }),
        )
        .child(label.into())
}

pub fn checkbox(
    id: impl Into<ElementId>,
    label: impl Into<String>,
    checked: bool,
    disabled: bool,
) -> Stateful<Div> {
    let interactive = !disabled;
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.0))
        .text_color(rgb(if disabled { COLOR_SUBTEXT } else { COLOR_TEXT }))
        .cursor(if interactive {
            CursorStyle::PointingHand
        } else {
            CursorStyle::Arrow
        })
        .when(disabled, |item| item.opacity(0.55))
        .child(
            div()
                .size(px(16.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(3.0))
                .border_1()
                .border_color(rgb(if checked { COLOR_BLUE } else { COLOR_BORDER }))
                .bg(rgb(if checked { COLOR_BLUE } else { COLOR_PANEL }))
                // Electron's compact checkbox mark is smaller than action icons.
                .text_size(px(12.0))
                .text_color(rgb(0xFFFFFF))
                .child(if checked { "✓" } else { "" }),
        )
        .child(label.into())
}

pub fn switch(id: &'static str, checked: bool, disabled: bool) -> Stateful<Div> {
    let interactive = !disabled;
    div()
        .id(id)
        .w(px(38.0))
        .h(px(22.0))
        .p(px(2.0))
        .flex()
        .items_center()
        .rounded(px(11.0))
        .bg(rgb(if checked { COLOR_BLUE } else { COLOR_BORDER }))
        .cursor(if interactive {
            CursorStyle::PointingHand
        } else {
            CursorStyle::Arrow
        })
        .when(interactive, |item| {
            item.hover(|style| style.bg(rgb(if checked { COLOR_BLUE_HOVER } else { 0xC8D1DD })))
        })
        .when(disabled, |item| item.opacity(0.55))
        .child(
            div()
                .size(px(18.0))
                .rounded(px(9.0))
                .bg(rgb(COLOR_PANEL))
                .when(checked, |knob| knob.ml(px(16.0))),
        )
}

pub fn inline_action(
    id: impl Into<ElementId>,
    label: impl Into<String>,
    active: bool,
    danger: bool,
) -> Stateful<Div> {
    let color = if danger {
        COLOR_DANGER
    } else if active {
        COLOR_BLUE
    } else {
        COLOR_SUBTEXT
    };
    div()
        .id(id)
        .px(px(6.0))
        .py(px(3.0))
        .rounded(px(4.0))
        .text_xs()
        .text_color(rgb(color))
        .cursor(CursorStyle::PointingHand)
        .hover(|style| {
            style
                .bg(rgb(if danger { 0xFFF1F0 } else { COLOR_PANEL_MUTED }))
                .text_color(rgb(if danger { COLOR_DANGER } else { COLOR_TEXT }))
        })
        .child(label.into())
}

pub fn icon_button(
    id: impl Into<ElementId>,
    label: impl Into<String>,
    danger: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(24.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(5.0))
        // Electron's iconfont uses 16px for ordinary action icons.
        .text_size(px(16.0))
        .text_color(rgb(if danger { COLOR_DANGER } else { COLOR_SUBTEXT }))
        .cursor(CursorStyle::PointingHand)
        .hover(|style| {
            style
                .bg(rgb(if danger { 0xFFF1F0 } else { COLOR_BORDER }))
                .text_color(rgb(if danger { COLOR_DANGER } else { COLOR_TEXT }))
        })
        .child(label.into())
}

/// Icon button variant for Electron's raster icon assets.
///
/// The hit target remains 24px while the visible icon follows Electron's
/// 16px action-icon size. Keeping those dimensions separate preserves the
/// click area and prevents the glyph from appearing oversized.
pub fn icon_button_image(
    id: impl Into<ElementId>,
    source: impl Into<ImageSource>,
    icon_size: f32,
    danger: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(24.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(5.0))
        .cursor(CursorStyle::PointingHand)
        .hover(|style| {
            style
                .bg(rgb(if danger { 0xFFF1F0 } else { COLOR_BORDER }))
                .text_color(rgb(if danger { COLOR_DANGER } else { COLOR_TEXT }))
        })
        .child(img(source).size(px(icon_size)))
}

pub fn sidebar_item(
    id: &'static str,
    icon: impl Into<String>,
    label: impl Into<String>,
    active: bool,
    disabled: bool,
) -> Stateful<Div> {
    let interactive = !disabled;
    div()
        .id(id)
        .w(px(48.0))
        .h(px(54.0))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(2.0))
        .rounded(px(5.0))
        .bg(rgba(0x00000000))
        .text_color(rgb(if active { COLOR_BLUE } else { COLOR_SUBTEXT }))
        .when(active, |item| item.bg(rgb(0xD8E9FF)))
        .cursor(if interactive {
            CursorStyle::PointingHand
        } else {
            CursorStyle::Arrow
        })
        .when(interactive, |item| {
            item.hover(|style| style.bg(rgb(0xE4EEF8)))
        })
        .when(disabled, |item| item.opacity(0.55))
        // Electron's navigation icon is 22px and its label is 11px.
        .child(div().text_size(px(22.0)).child(icon.into()))
        .child(div().text_size(px(11.0)).child(label.into()))
}

pub fn tab(
    id: &'static str,
    label: impl Into<String>,
    active: bool,
    disabled: bool,
) -> Stateful<Div> {
    let interactive = !disabled;
    div()
        .id(id)
        .h(px(36.0))
        .px(px(12.0))
        .flex()
        .items_center()
        .justify_center()
        .border_b_2()
        .border_color(rgb(if active { COLOR_BLUE } else { 0x00000000 }))
        .text_color(rgb(if active { COLOR_BLUE } else { COLOR_SUBTEXT }))
        .cursor(if interactive {
            CursorStyle::PointingHand
        } else {
            CursorStyle::Arrow
        })
        .when(interactive, |item| {
            item.hover(|style| style.text_color(rgb(COLOR_BLUE)).bg(rgb(COLOR_PANEL_MUTED)))
        })
        .when(disabled, |item| item.opacity(0.55))
        .child(label.into())
}

pub fn list_item(id: impl Into<ElementId>, active: bool, height: f32) -> Stateful<Div> {
    div()
        .id(id)
        .w_full()
        .h(px(height))
        .px(px(10.0))
        .flex()
        .items_center()
        .rounded(px(6.0))
        .bg(rgb(if active { 0xEAF2FF } else { COLOR_PANEL }))
        .hover(|style| style.bg(rgb(0xF0F4FA)))
        .cursor(CursorStyle::PointingHand)
}

pub fn list(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .bg(rgb(COLOR_PANEL))
}

pub fn toast(id: &'static str, text: impl Into<String>, danger: bool) -> Stateful<Div> {
    div()
        .id(id)
        .max_w(px(420.0))
        .px(px(14.0))
        .py(px(10.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(rgb(if danger { 0xFFCCC7 } else { COLOR_BORDER }))
        .bg(rgb(if danger { 0xFFF2F0 } else { COLOR_PANEL }))
        .text_sm()
        .text_color(rgb(if danger { 0xA8071A } else { COLOR_TEXT }))
        .shadow_lg()
        .child(text.into())
}

pub struct Tooltip(pub String);

impl gpui::Render for Tooltip {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        tooltip("tooltip", self.0.clone())
    }
}

pub fn tooltip(id: &'static str, text: impl Into<String>) -> Stateful<Div> {
    div()
        .id(id)
        .px(px(8.0))
        .py(px(5.0))
        .rounded(px(4.0))
        .bg(rgb(0x1F1F1F))
        .text_xs()
        .text_color(rgb(0xFFFFFF))
        .shadow_md()
        .child(text.into())
}
