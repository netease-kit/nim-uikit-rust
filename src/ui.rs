//! Rune UIKit primitives.
//!
//! GPUI intentionally exposes rendering and input primitives instead of a
//! browser-like widget set. This module is the shared visual/interaction layer
//! for the UIKit so pages do not each invent their own button, field, or modal
//! behavior.

#![allow(dead_code)]

use gpui::{CursorStyle, Div, FocusHandle, Stateful, div, prelude::*, rgb, rgba};

pub mod i18n;
use i18n::t;
pub mod avatar;
pub mod components;
pub mod emoji;
mod links;
pub mod markdown;
pub mod media;
pub mod scroll;
pub mod targets;
use targets::TargetExt;
pub mod text_input;

pub const COLOR_TEXT: u32 = 0x1F1F1F;
pub const COLOR_SUBTEXT: u32 = 0x8C8C8C;
pub const COLOR_BORDER: u32 = 0xE9EFF5;
pub const COLOR_PANEL: u32 = 0xFFFFFF;
pub const COLOR_PANEL_MUTED: u32 = 0xF3F5F7;
pub const COLOR_BLUE: u32 = 0x2A6BF2;
pub const COLOR_BLUE_HOVER: u32 = 0x1D5CDB;
pub const COLOR_DANGER: u32 = 0xFF4D4F;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Login,
    Default,
    Text,
    Danger,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonSize {
    Small,
    Medium,
    Large,
}

/// A shared button shell. The caller attaches the page-specific `on_click`
/// listener, while this function owns the consistent UIKit states.
pub fn button(
    id: &'static str,
    label: impl Into<String>,
    variant: ButtonVariant,
    size: ButtonSize,
    disabled: bool,
    loading: bool,
) -> Stateful<Div> {
    let interactive = !disabled && !loading;
    let (height, horizontal_padding) = match size {
        ButtonSize::Small => (30.0, 10.0),
        ButtonSize::Medium => (36.0, 14.0),
        ButtonSize::Large => (40.0, 18.0),
    };
    let label = if loading {
        t("加载中…").to_owned()
    } else {
        label.into()
    };

    let button = div()
        .id(id)
        .action(id, label.clone(), interactive)
        .h(gpui::px(height))
        .px(gpui::px(horizontal_padding))
        .flex()
        .items_center()
        .justify_center()
        .gap(gpui::px(6.0))
        .text_size(gpui::px(14.0))
        .rounded(gpui::px(8.0))
        .cursor(if interactive {
            CursorStyle::PointingHand
        } else {
            CursorStyle::Arrow
        });

    let button = match variant {
        ButtonVariant::Primary => button
            .bg(rgb(if interactive { COLOR_BLUE } else { 0xD9D9D9 }))
            .text_color(rgb(if interactive { 0xFFFFFF } else { COLOR_SUBTEXT })),
        ButtonVariant::Login => button
            .bg(rgb(0x409EFF))
            .text_color(rgb(0xFFFFFF))
            .rounded(gpui::px(4.0))
            .font_weight(gpui::FontWeight(500.)),
        ButtonVariant::Default => button
            .border_1()
            .border_color(rgb(COLOR_BORDER))
            .bg(rgb(COLOR_PANEL))
            .text_color(rgb(if interactive {
                COLOR_TEXT
            } else {
                COLOR_SUBTEXT
            })),
        ButtonVariant::Text => {
            button.text_color(rgb(if interactive { COLOR_SUBTEXT } else { 0xBFBFBF }))
        }
        ButtonVariant::Danger => button
            .bg(rgb(if interactive { COLOR_DANGER } else { 0xFFD6D6 }))
            .text_color(rgb(if interactive { 0xFFFFFF } else { COLOR_SUBTEXT })),
    };

    if !interactive {
        let opacity = if variant == ButtonVariant::Login {
            0.5
        } else {
            0.75
        };
        return button.opacity(opacity).child(label);
    }

    match variant {
        ButtonVariant::Primary => button
            .hover(|style| style.bg(rgb(COLOR_BLUE_HOVER)))
            .active(|style| style.opacity(0.86))
            .child(label),
        ButtonVariant::Login => button
            .hover(|style| style.bg(rgb(0x66B1FF)))
            .active(|style| style.opacity(0.86))
            .child(label),
        ButtonVariant::Default => button
            .hover(|style| style.bg(rgb(COLOR_PANEL_MUTED)).text_color(rgb(COLOR_TEXT)))
            .active(|style| style.opacity(0.86))
            .child(label),
        ButtonVariant::Text => button
            .hover(|style| style.bg(rgb(COLOR_PANEL_MUTED)).text_color(rgb(COLOR_TEXT)))
            .active(|style| style.opacity(0.86))
            .child(label),
        ButtonVariant::Danger => button
            .hover(|style| style.bg(rgb(0xD9363E)))
            .active(|style| style.opacity(0.86))
            .child(label),
    }
}

/// Shared single-line field shell. Text editing itself is implemented with
/// GPUI's `EntityInputHandler`/`ElementInputHandler`; this shell only owns the
/// common Ant-style layout and visual states.
pub fn input_shell(id: &'static str, focus: &FocusHandle, disabled: bool) -> Stateful<Div> {
    // The shell shares the editor focus for styling. Only the inner
    // RuneTextInput participates in keyboard traversal.
    let focus = focus.clone().tab_stop(false);
    div()
        .id(id)
        .field(id)
        .track_focus(&focus)
        .cursor(if disabled {
            CursorStyle::Arrow
        } else {
            CursorStyle::IBeam
        })
        .h(gpui::px(40.0))
        .w_full()
        .px(gpui::px(12.0))
        .flex()
        .items_center()
        .gap(gpui::px(8.0))
        .text_size(gpui::px(14.0))
        .bg(rgb(if disabled {
            0xF5F5F5
        } else {
            COLOR_PANEL_MUTED
        }))
        .border_1()
        .border_color(rgb(COLOR_BORDER))
        .rounded(gpui::px(8.0))
        .when(!disabled, |field| {
            field.focus(|style| style.border_color(rgb(COLOR_BLUE)).bg(rgb(COLOR_PANEL)))
        })
        .when(disabled, |field| field.opacity(0.65))
}

/// Shared multi-line field shell used by the composer and AI prompt editor.
pub fn textarea_shell(id: &'static str, focus: &FocusHandle, disabled: bool) -> Stateful<Div> {
    // The shell shares the editor focus for styling. Only the inner
    // RuneTextInput participates in keyboard traversal.
    let focus = focus.clone().tab_stop(false);
    div()
        .id(id)
        .field(id)
        .track_focus(&focus)
        .cursor(if disabled {
            CursorStyle::Arrow
        } else {
            CursorStyle::IBeam
        })
        .flex_1()
        .flex()
        .flex_col()
        .min_h(gpui::px(42.0))
        .max_h(gpui::px(128.0))
        .px(gpui::px(14.0))
        .py(gpui::px(10.0))
        .text_size(gpui::px(14.0))
        .bg(rgb(if disabled {
            0xF5F5F5
        } else {
            COLOR_PANEL_MUTED
        }))
        .border_1()
        .border_color(rgb(COLOR_BORDER))
        .rounded(gpui::px(10.0))
        .when(!disabled, |field| {
            field.focus(|style| style.border_color(rgb(COLOR_BLUE)).bg(rgb(COLOR_PANEL)))
        })
        .when(disabled, |field| field.opacity(0.65))
}

/// Shared modal backdrop. The caller supplies the click-to-close listener and
/// the centered modal body.
pub fn modal_backdrop(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x00000066))
}

/// Shared centered modal panel.
pub fn modal_panel() -> Div {
    div()
        .p(gpui::px(22.0))
        .bg(rgb(COLOR_PANEL))
        .border_1()
        .border_color(rgb(COLOR_BORDER))
        .rounded(gpui::px(12.0))
        .shadow_lg()
        .flex()
        .flex_col()
        .gap(gpui::px(14.0))
}

/// Shared menu item shell.
pub fn menu_item(id: &'static str, disabled: bool) -> Stateful<Div> {
    let item = div()
        .id(id)
        .h(gpui::px(34.0))
        .px(gpui::px(10.0))
        .flex()
        .items_center()
        .rounded(gpui::px(6.0))
        .text_sm()
        .text_color(rgb(if disabled { COLOR_SUBTEXT } else { COLOR_TEXT }))
        .cursor(if disabled {
            CursorStyle::Arrow
        } else {
            CursorStyle::PointingHand
        });
    if disabled {
        item.opacity(0.55)
    } else {
        item.hover(|style| style.bg(rgb(COLOR_PANEL_MUTED)))
    }
}
