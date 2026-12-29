//! Use the same painted, clipped bounds for testing and the optional AppKit bridge.
//! This canvas has no hitbox. Input and button events still go through GPUI.
use super::i18n::t;
use gpui::{Bounds, Div, Pixels, Stateful, canvas, prelude::*};
use std::cell::RefCell;

#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub key: String,
    pub label: String,
    pub field: Option<&'static str>,
    pub bounds: Bounds<Pixels>,
    pub enabled: bool,
}

thread_local! {
    static TARGETS: RefCell<Vec<Target>> = const { RefCell::new(Vec::new()) };
}

pub fn enabled() -> bool {
    #[cfg(target_os = "macos")]
    {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        cfg!(test)
            || *ENABLED.get_or_init(|| {
                std::env::var("NIM_ENABLE_ACCESSIBILITY")
                    .is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            })
    }
    #[cfg(not(target_os = "macos"))]
    cfg!(test)
}

pub fn snapshot() -> Vec<Target> {
    TARGETS.with_borrow(Clone::clone)
}

pub fn start_layer() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |_, _, _, _| TARGETS.with_borrow_mut(Vec::clear),
    )
    .absolute()
}

pub trait TargetExt: Sized {
    fn action(self, key: impl Into<String>, label: impl Into<String>, enabled: bool) -> Self;
    fn field(self, key: &'static str) -> Self;
    fn target(self, key: String, label: String, field: Option<&'static str>, enabled: bool)
    -> Self;
}

impl TargetExt for Stateful<Div> {
    fn action(self, key: impl Into<String>, label: impl Into<String>, interactive: bool) -> Self {
        if !enabled() {
            return self;
        }
        self.target(key.into(), label.into(), None, interactive)
    }
    fn field(self, key: &'static str) -> Self {
        if !enabled() {
            return self;
        }
        let label = match key {
            "login-token" | "login-sms-code" | "login-app-key" => return self,
            "login-account" => t("账号"),
            "login-mobile" => t("手机号"),
            "search-input" => t("搜索会话"),
            "contact-search-input" => t("搜索联系人"),
            "message-search-input" => t("搜索当前会话"),
            "message-composer" => t("消息输入"),
            "add-friend-search-input" => t("添加好友账号"),
            "create-team-name-input" => t("群名称"),
            "create-team-search-input" => t("搜索好友"),
            "join-team-id-input" => t("群 ID"),
            "team-member-account" => t("搜索群成员"),
            "profile-name" => t("昵称"),
            "profile-mobile" => t("手机"),
            "profile-email" => t("邮箱"),
            "profile-sign" => t("个性签名"),
            "forward-search-input" => t("转发搜索"),
            "forward-comment-input" => t("转发留言"),
            "friend-alias" | "card-alias" => t("好友备注"),
            "topic-search" => t("搜索子会话"),
            "topic-name" => t("子会话名称"),
            "robot-name" => t("机器人昵称"),
            _ => key,
        };
        self.target(key.into(), label.into(), Some(key), true)
    }
    fn target(
        self,
        key: String,
        label: String,
        field: Option<&'static str>,
        enabled: bool,
    ) -> Self {
        self.child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let bounds = bounds.intersect(&window.content_mask().bounds);
                    if bounds.size.width > gpui::px(0.) && bounds.size.height > gpui::px(0.) {
                        TARGETS.with_borrow_mut(|list| {
                            list.push(Target {
                                key,
                                label,
                                field,
                                bounds,
                                enabled,
                            })
                        });
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
    }
}
