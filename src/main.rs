#![allow(dead_code)]

// Both format strings are checked by Rust and user data is interpolated last.
macro_rules! tr_format {
    ($zh:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if crate::ui::i18n::english() {format!($en $(, $arg)*)} else {format!($zh $(, $arg)*)}
    };
}
use ui::i18n::t;

mod about;
#[cfg(test)]
mod acceptance;
mod attachments;
mod bot_chat;
mod chat;
mod chat_settings;
mod conversation_list;
mod robots;
mod topics;
mod user_card;
mod window_close;
use chat_settings::Sheet;
use store::TeamAction;
mod collections;
mod contacts;
mod forwarding;
mod global_search;
mod history;
mod login;
mod mentions;
mod notifications;
mod playback;
mod profile;
mod reactions;
mod receipts;
use chat::ChatPopup;
use forwarding::{ForwardSource, Transcript};
use store::{ContactApplication, ContactStore, MemberAction};
use store::{ConversationAction, ConversationStore, Profile, Setting};
#[cfg_attr(target_os = "macos", allow(unsafe_code))]
#[cfg(target_os = "macos")]
mod mac_accessibility;
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod native;
use im_kit_rune_ui::{model, sdk, store};
mod ui;
#[cfg(test)]
mod window_tests;

use futures_util::StreamExt;
use gpui::{
    AnyElement, AnyWindowHandle, App, Application, Bounds, Context, CursorStyle, Entity,
    FocusHandle, Image, ImageFormat, ImageSource, KeyDownEvent, MouseButton, ObjectFit, Render,
    Window, WindowBounds, WindowOptions, div, img, prelude::*, px, rgb, rgba, size,
};
use nim::TeamMemberRole;
use std::{collections::HashMap, path::PathBuf, sync::Arc, time::Duration};

use model::{
    AttachmentPreview, ChatMessage, ContactRow, ContactSection, LoginField, LoginMode, MainTab,
    Page, p2p_conversation_id, parse_conversation_id,
};

fn format_time(timestamp: u64) -> String {
    let value = model::format_time(timestamp);
    if value == "昨天" {
        t("昨天").into()
    } else {
        value
    }
}

const BG: u32 = 0xF5F5F5;
const PANEL: u32 = 0xFFFFFF;
const PANEL_MUTED: u32 = 0xF3F5F7;
const HEADER: u32 = 0xE7F2FC;
const SIDEBAR: u32 = 0xE9F1F8;
const TEXT: u32 = 0x1F1F1F;
const SUBTEXT: u32 = 0x8C8C8C;
const BORDER: u32 = 0xE9EFF5;
const BLUE: u32 = 0x2A6BF2;
const DANGER: u32 = 0xFF4D4F;

use ui::avatar::avatar;
use ui::targets::TargetExt;

/// Embed the complete icon set. The app bundle must never read the source checkout.
fn electron_image_source(name: &str) -> ImageSource {
    use std::sync::OnceLock;
    static ASSETS: OnceLock<HashMap<&str, Arc<Image>>> = OnceLock::new();
    macro_rules! icons {
        ($($file:literal),+ $(,)?) => {
            HashMap::from([$(($file, Arc::new(Image::from_bytes(ImageFormat::Png, include_bytes!(concat!("../assets/electron/",$file)).to_vec())))),+])
        }
    }
    let icons = ASSETS.get_or_init(|| {
        icons!(
            "about-logo.png",
            "icon-warning.png",
            "read.png",
            "icon-top.png",
            "icon-cancel-top.png",
            "icon-cancel-mute.png",
            "icon-mute.png",
            "icon-xiaoximiandarao.png",
            "icon-Excel.png",
            "icon-PPT.png",
            "icon-RAR1.png",
            "icon-Word.png",
            "icon-qita.png",
            "icon-shipin.png",
            "icon-tupian2.png",
            "icon-weizhiwenjian.png",
            "icon-yinle.png",
            "bot.png",
            "icon-delete.png",
            "icon-lahei.png",
            "icon-more-white.png",
            "icon-down-arrow.png",
            "icon-More.png",
            "icon-huifu.png",
            "quick-comment.png",
            "icon-zhuanfa.png",
            "icon-biaoqing.png",
            "icon-tupian.png",
            "icon-chat-history.png",
            "icon-send-selected.png",
            "sending.png",
            "file.png",
            "collection.png",
            "contact-selected.png",
            "contact.png",
            "conversation-selected.png",
            "conversation.png",
            "empty.png",
            "eye-off.png",
            "eye.png",
            "groupAvatar1.png",
            "groupAvatar2.png",
            "groupAvatar3.png",
            "groupAvatar4.png",
            "groupAvatar5.png",
            "icon-addition.png",
            "icon-chuangjianqunzu.png",
            "icon-friend.png",
            "icon-guanbi.png",
            "icon-jiantou.png",
            "icon-join.png",
            "icon-lahei2.png",
            "icon-shezhi.png",
            "icon-shezhi1.png",
            "icon-shipin8.png",
            "icon-sousuo.png",
            "icon-team2.png",
            "icon-tianjiaanniu.png",
            "icon-tianjiahaoyou.png",
            "icon-tuichudenglu.png",
            "icon-wenjian.png",
            "icon-yanzheng.png",
            "icon-yuyin1.png",
            "icon-yuyin2.png",
            "icon-yuyin3.png",
            "icon-zhankai.png",
            "icon-zhongyingwen.png",
            "login-bg.png",
            "logo.png",
            "me-selected.png",
            "me.png",
            "setting.png",
            "shezhi.png",
            "welcome-cloud.png",
            "welcome.png",
            "welcome-bottom.png",
        )
    });
    icons
        .get(name)
        .unwrap_or(&icons["empty.png"])
        .clone()
        .into()
}

fn electron_img(name: &str) -> gpui::Img {
    img(electron_image_source(name))
}

#[derive(Clone, Debug)]
enum ConfirmAction {
    DeleteFriend(String),
    BlockFriend(String, bool),
    RemoveAiArchive(String),
    DeleteCollection(String),
    DeleteSelection(store::Selection),
    DeleteConversation(String),
    DeleteGroup(String),
    LeaveTeam(String),
    ChangeTeam(String, TeamAction),
    Logout,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToastKind {
    Info,
    Success,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ForwardTab {
    Recent,
    Friends,
    Teams,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ForwardTarget {
    id: String,
    conversation_id: String,
    title: String,
    subtitle: String,
}

#[derive(Clone, Debug)]
struct Toast {
    kind: ToastKind,
    text: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum ChatLayer {
    #[default]
    Chat,
    Selecting,
    Forward,
    History,
    Settings(Sheet),
    Form(&'static str),
    CardEditable,
    Dialog,
}

pub struct ImKitApp {
    chat_layer: ChatLayer,
    robot: robots::Form,
    card: user_card::Card,
    card_focus_observed: bool,
    topic: topics::View,
    chat_focus: FocusHandle,
    store: store::RootStore,
    subscriptions: Option<gpui::Task<()>>,
    page: Page,
    active_tab: MainTab,
    login_mode: LoginMode,
    fixed_login_mode: bool,
    app_key: String,
    account: String,
    token: String,
    show_token: bool,
    mobile: String,
    sms_code: String,
    sms_api_base_url: String,
    sms: store::SmsStore,
    login_welcome: bool,
    mobile_blurred: bool,
    sms_blurred: bool,
    login_observed: bool,
    remember_login: bool,
    auto_login_pending: bool,
    login_busy: bool,
    auto_login_ready: bool,
    search_open: bool,
    conversation_width: gpui::Pixels,
    resize_origin: Option<(gpui::Pixels, gpui::Pixels)>,
    search: String,
    contact_search: String,
    message_search: String,
    login_error: String,
    status: String,
    contact_section: ContactSection,
    profile_name: String,
    profile_sign: String,
    profile_email: String,
    profile_mobile: String,
    profile_gender: u32,
    profile_photo: Option<PathBuf>,
    profile_open: bool,
    profile_saving: bool,
    gender_open: bool,
    friend_alias: String,
    team_name: String,
    team_intro: String,
    team_announcement: String,
    team_member_account: String,
    chat_settings: Option<Sheet>,
    team_permission: Option<&'static str>,
    team_selection: Vec<String>,
    initial_managers: Vec<String>,
    team_avatar: Option<String>,
    mention_composing: bool,
    mention_picker: Option<mentions::Picker>,
    team_nick: String,
    team_busy: bool,
    forward_source: Option<ForwardSource>,
    forward_busy: bool,
    transcripts: Vec<Transcript>,
    transcript_revision: u64,
    forward_tab: ForwardTab,
    forward_search: String,
    forward_selected: Vec<ForwardTarget>,
    forward_comment: String,
    conversation_group_dropdown_open: bool,
    group_name: String,
    sdk_initialized: bool,
    toast: Option<Toast>,
    confirm_action: Option<ConfirmAction>,
    hovered_message: Option<String>,
    chat_popup: Option<(ChatPopup, gpui::Point<gpui::Pixels>)>,
    history_scroll: gpui::ScrollHandle,
    highlighted: Option<String>,
    jumped: bool,
    jump_revision: u64,
    recall_timer_pending: bool,
    reading_position: Option<(String, ui::scroll::Placement)>,
    unread_below: bool,
    message_scroll: ui::scroll::MessageScroll,
    playback: playback::Controller,
    preview_attachment: Option<AttachmentPreview>,
    preview_message_id: Option<String>,
    photo_zoom: ui::media::PhotoZoom,
    collection_scroll: gpui::ScrollHandle,
    bot_scroll: gpui::ScrollHandle,
    ai_tasks: HashMap<String, gpui::Task<()>>,
    window_active: bool,
    #[cfg(test)]
    receipt_fixture: Option<(String, String, String)>,
    stranger_dismissed: bool,
    window_handle: Option<AnyWindowHandle>,
    desktop: store::DesktopPreferences,
    close_ui: window_close::CloseUi,
    about: Option<about::About>,
    language_open: bool,
    settings_menu_open: bool,
    settings_modal_open: bool,
    add_menu_open: bool,
    add_friend_modal_open: bool,
    add_friend_search: String,
    create_team_modal_open: bool,
    create_team_name: String,
    create_team_search: String,
    create_team_selected: Vec<String>,
    create_team_avatar: usize,
    create_team_busy: bool,
    create_discussion: bool,
    message_search_open: bool,
    group_controls_open: bool,
    join_team_modal_open: bool,
    join_team_id: String,
    text_inputs: HashMap<&'static str, Entity<ui::text_input::RuneTextInput>>,
}

/// Reject completions from a previous login, even when the same account reopens.
struct SessionHandle {
    generation: u64,
    view: gpui::WeakEntity<ImKitApp>,
}
impl SessionHandle {
    fn update(
        &self,
        cx: &mut gpui::AsyncApp,
        f: impl FnOnce(&mut ImKitApp, &mut Context<ImKitApp>),
    ) {
        let _ = self.view.update(cx, |app, cx| {
            if app.store.session() == self.generation {
                f(app, cx)
            }
        });
    }
}

impl ImKitApp {
    fn session_handle(&self, cx: &Context<Self>) -> SessionHandle {
        SessionHandle {
            generation: self.store.session(),
            view: cx.entity().downgrade(),
        }
    }

    // GPUI owns scheduling. The request and its state transition are independent of the view.
    fn run_request<T: 'static>(
        &self,
        cx: &mut Context<Self>,
        request: impl Future<Output = T> + 'static,
        complete: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let weak = self.session_handle(cx);
        cx.spawn(async move |_, cx| {
            let result = request.await;
            weak.update(cx, |app, cx| {
                complete(app, result, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn new(cx: &mut Context<Self>) -> Self {
        let data_dir = sdk::data_dir();
        let desktop = if cfg!(test) {
            Default::default()
        } else {
            store::DesktopPreferences::load(&data_dir)
        };
        ui::i18n::set(desktop.language);
        let saved_login = if cfg!(test) {
            None
        } else {
            sdk::load_saved_login(&data_dir)
        };
        let env_or_saved = |name: &str, saved: Option<&String>| {
            std::env::var(name)
                .ok()
                .filter(|value| !value.trim().is_empty())
                .or_else(|| saved.cloned())
                .unwrap_or_default()
        };
        let has_env_login = ["NIM_APP_KEY", "NIM_ACCOUNT", "NIM_TOKEN"]
            .iter()
            .all(|name| {
                std::env::var(name)
                    .ok()
                    .is_some_and(|value| !value.trim().is_empty())
            });
        let options =
            store::LoginOptions::parse(&std::env::var("NIM_LOGIN_MODE").unwrap_or_default());
        let auto_login_pending = !cfg!(test)
            && std::env::var("NIM_AUTO_LOGIN")
                .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
                .unwrap_or(false)
            && (saved_login.is_some() || has_env_login);
        let remember_login = std::env::var("NIM_REMEMBER_LOGIN")
            .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
            .unwrap_or(saved_login.is_some());
        let app_key = env_or_saved(
            "NIM_APP_KEY",
            saved_login.as_ref().map(|value| &value.app_key),
        );
        let account = env_or_saved(
            "NIM_ACCOUNT",
            saved_login.as_ref().map(|value| &value.account),
        );
        let token = env_or_saved("NIM_TOKEN", saved_login.as_ref().map(|value| &value.token));
        let mobile = env_or_saved(
            "NIM_MOBILE",
            saved_login.as_ref().map(|value| &value.mobile),
        );
        let token_input = cx.new(|cx| {
            ui::text_input::RuneTextInput::new_masked(token.clone(), "请输入登录令牌", cx)
        });
        let make_input = |cx: &mut Context<Self>, initial: String, placeholder: &'static str| {
            cx.new(|cx| ui::text_input::RuneTextInput::new(initial, placeholder, cx))
        };
        let mut text_inputs = HashMap::new();
        text_inputs.insert(
            "login-app-key",
            cx.new(|cx| {
                ui::text_input::RuneTextInput::new(app_key.clone(), "请输入应用 ID（AppKey）", cx)
                    .private()
            }),
        );
        text_inputs.insert(
            "login-account",
            make_input(cx, account.clone(), "请输入账号"),
        );
        text_inputs.insert("login-token", token_input);
        text_inputs.insert(
            "login-mobile",
            cx.new(|cx| {
                ui::text_input::RuneTextInput::new(mobile.clone(), "请输入手机号", cx)
                    .with_digits(11)
                    .with_font_size(px(16.))
            }),
        );
        text_inputs.insert(
            "login-sms-code",
            cx.new(|cx| {
                ui::text_input::RuneTextInput::new("", "请输入验证码", cx)
                    .private()
                    .with_digits(8)
                    .with_font_size(px(16.))
            }),
        );
        text_inputs.insert("search-input", make_input(cx, String::new(), "搜索"));
        text_inputs.insert(
            "contact-search-input",
            make_input(cx, String::new(), "搜索联系人"),
        );
        text_inputs.insert(
            "message-search-input",
            make_input(cx, String::new(), "搜索聊天内容"),
        );
        text_inputs.insert(
            "forward-search-input",
            make_input(cx, String::new(), "搜索"),
        );
        text_inputs.insert(
            "forward-comment-input",
            make_input(cx, String::new(), "留言"),
        );
        text_inputs.insert(
            "message-composer",
            cx.new(|cx| {
                ui::text_input::RuneTextarea::new_textarea(
                    String::new(),
                    "输入消息，按 Enter 发送…",
                    cx,
                )
                .with_auto_rows(1, 4, px(20.))
            }),
        );
        text_inputs.insert(
            "add-friend-search-input",
            make_input(cx, String::new(), "请输入账号"),
        );
        text_inputs.insert(
            "create-team-name-input",
            cx.new(|cx| ui::text_input::RuneTextInput::new("", "请输入群名称", cx).with_limit(30)),
        );
        text_inputs.insert(
            "create-team-search-input",
            make_input(cx, String::new(), "搜索好友"),
        );
        text_inputs.insert(
            "join-team-id-input",
            make_input(cx, String::new(), "请输入群组 ID"),
        );
        text_inputs.insert(
            "team-nick",
            cx.new(|cx| ui::text_input::RuneTextInput::new("", "请输入群昵称", cx).with_limit(15)),
        );
        for (id, placeholder, limit) in [
            ("profile-name", "请输入昵称", 15),
            ("profile-sign", "请输入个性签名", 50),
            ("profile-email", "请输入邮箱", 30),
            ("profile-mobile", "请输入手机号", 11),
        ] {
            text_inputs.insert(
                id,
                cx.new(|cx| {
                    let input = ui::text_input::RuneTextInput::new("", placeholder, cx);
                    if id == "profile-mobile" {
                        input.with_digits(limit)
                    } else {
                        input.with_limit(limit)
                    }
                }),
            );
        }
        for (id, placeholder) in [
            ("friend-alias", "请输入备注"),
            ("team-name", "请输入群名称"),
            ("team-intro", "请输入群简介"),
            ("team-announcement", "请输入群公告"),
            ("team-member-account", "搜索群成员"),
            ("group-name", "请输入分组名称"),
        ] {
            text_inputs.insert(id, make_input(cx, String::new(), placeholder));
        }
        text_inputs.insert(
            "ai-prompt",
            cx.new(|cx| {
                ui::text_input::RuneTextarea::new_textarea(String::new(), "请输入问题", cx)
            }),
        );
        text_inputs.insert(
            "robot-name",
            cx.new(|cx| {
                ui::text_input::RuneTextInput::new("", "请输入机器人名称", cx).with_limit(15)
            }),
        );
        text_inputs.insert(
            "topic-name",
            cx.new(|cx| {
                ui::text_input::RuneTextInput::new("", "请输入子会话名称", cx).with_limit(20)
            }),
        );
        text_inputs.insert(
            "topic-search",
            cx.new(|cx| {
                ui::text_input::RuneTextInput::new("", "搜索子会话", cx).with_font_size(px(12.))
            }),
        );
        text_inputs.insert(
            "card-alias",
            cx.new(|cx| ui::text_input::RuneTextInput::new("", "设置备注", cx).with_limit(15)),
        );
        let mobile = text_inputs["login-mobile"].read(cx).value().to_owned();
        for (&key, input) in &text_inputs {
            cx.observe(input, move |app, editor, cx| {
                app.input_changed(key, editor.read(cx).value().to_owned(), cx);
            })
            .detach();
        }
        if auto_login_pending || ui::targets::enabled() && !cfg!(test) {
            let weak = cx.entity().downgrade();
            cx.spawn(async move |_, cx| {
                loop {
                    smol::Timer::after(Duration::from_millis(60)).await;
                    if !weak
                        .update(cx, |app, cx| {
                            app.poll_native_controls(cx);
                            app.auto_login_pending || ui::targets::enabled()
                        })
                        .unwrap_or(false)
                    {
                        break;
                    }
                }
            })
            .detach();
        }
        Self {
            store: store::RootStore::default(),
            subscriptions: None,
            page: Page::Login,
            active_tab: MainTab::Conversations,
            login_mode: options.mode,
            fixed_login_mode: options.fixed,
            app_key,
            account,
            token,
            show_token: false,
            mobile,
            sms_code: String::new(),
            sms_api_base_url: std::env::var("NIM_SMS_API_BASE_URL").unwrap_or_default(),
            sms: Default::default(),
            login_welcome: options.welcome && !auto_login_pending,
            mobile_blurred: false,
            sms_blurred: false,
            login_observed: false,
            remember_login,
            auto_login_pending,
            login_busy: false,
            auto_login_ready: false,
            search_open: false,
            conversation_width: px(250.),
            resize_origin: None,
            search: String::new(),
            contact_search: String::new(),
            message_search: String::new(),
            login_error: String::new(),
            status: t("等待登录").to_owned(),
            contact_section: ContactSection::None,
            profile_name: String::new(),
            profile_sign: String::new(),
            profile_email: String::new(),
            profile_mobile: String::new(),
            profile_gender: 0,
            profile_photo: None,
            profile_open: false,
            profile_saving: false,
            gender_open: false,
            friend_alias: String::new(),
            team_name: String::new(),
            team_intro: String::new(),
            team_announcement: String::new(),
            team_member_account: String::new(),
            chat_settings: None,
            team_permission: None,
            team_selection: Vec::new(),
            initial_managers: Vec::new(),
            team_avatar: None,
            mention_composing: false,
            mention_picker: None,
            team_nick: String::new(),
            team_busy: false,
            forward_source: None,
            chat_layer: ChatLayer::Chat,
            robot: Default::default(),
            card: Default::default(),
            card_focus_observed: false,
            topic: Default::default(),
            chat_focus: cx.focus_handle(),
            forward_busy: false,
            transcripts: vec![],
            transcript_revision: 0,
            forward_tab: ForwardTab::Recent,
            forward_search: String::new(),
            forward_selected: Vec::new(),
            forward_comment: String::new(),
            conversation_group_dropdown_open: false,
            group_name: String::new(),
            sdk_initialized: false,
            toast: None,
            confirm_action: None,
            hovered_message: None,
            chat_popup: None,
            history_scroll: gpui::ScrollHandle::default(),
            highlighted: None,
            jumped: false,
            jump_revision: 0,
            recall_timer_pending: false,
            reading_position: None,
            unread_below: false,
            message_scroll: ui::scroll::MessageScroll::default(),
            playback: Default::default(),
            preview_attachment: None,
            preview_message_id: None,
            photo_zoom: Default::default(),
            collection_scroll: gpui::ScrollHandle::default(),
            bot_scroll: gpui::ScrollHandle::default(),
            ai_tasks: HashMap::new(),
            window_active: cfg!(test),
            #[cfg(test)]
            receipt_fixture: None,
            stranger_dismissed: false,
            window_handle: None,
            desktop,
            language_open: false,
            close_ui: Default::default(),
            about: None,
            settings_menu_open: false,
            settings_modal_open: false,
            add_menu_open: false,
            add_friend_modal_open: false,
            add_friend_search: String::new(),
            create_team_modal_open: false,
            create_team_name: String::new(),
            create_team_search: String::new(),
            create_team_selected: Vec::new(),
            create_team_avatar: 0,
            create_team_busy: false,
            create_discussion: false,
            message_search_open: false,
            group_controls_open: false,
            join_team_modal_open: false,
            join_team_id: String::new(),
            text_inputs,
        }
    }

    fn input_changed(&mut self, key: &str, value: String, cx: &mut Context<Self>) {
        let dest = match key {
            "login-app-key" => &mut self.app_key,
            "login-account" => &mut self.account,
            "login-token" => &mut self.token,
            "login-mobile" => &mut self.mobile,
            "login-sms-code" => &mut self.sms_code,
            "search-input" => &mut self.search,
            "contact-search-input" => &mut self.contact_search,
            "message-search-input" => &mut self.message_search,
            "forward-search-input" => &mut self.forward_search,
            "forward-comment-input" => &mut self.forward_comment,
            "message-composer" => {
                let changed = self.store.messages.set_draft(value);
                let composing = self.text_inputs[key].read(cx).is_composing();
                let finished_ime = self.mention_composing && !composing;
                self.mention_composing = composing;
                if changed || finished_ime || self.mention_picker.is_some() {
                    if changed
                        && !self.jumped
                        && !self.unread_below
                        && self.message_scroll.near_bottom(px(1.))
                    {
                        self.message_scroll.scroll_to_bottom();
                    }
                    self.update_picker(cx);
                    cx.notify();
                }
                return;
            }
            "topic-name" => &mut self.topic.name,
            "topic-search" => &mut self.topic.search,
            "robot-name" => return self.robot_name_changed(value, cx),
            "profile-name" => &mut self.profile_name,
            "profile-sign" => &mut self.profile_sign,
            "profile-email" => &mut self.profile_email,
            "profile-mobile" => &mut self.profile_mobile,
            "card-alias" => &mut self.card.alias,
            "friend-alias" => &mut self.friend_alias,
            "team-name" => &mut self.team_name,
            "team-nick" => &mut self.team_nick,
            "team-intro" => &mut self.team_intro,
            "team-announcement" => &mut self.team_announcement,
            "team-member-account" => &mut self.team_member_account,
            "group-name" => &mut self.group_name,
            "ai-prompt" => {
                if let Some(id) = self.store.directory.selected()
                    && self.store.ai.set_draft(id, value)
                {
                    cx.notify();
                }
                return;
            }
            "add-friend-search-input" => &mut self.add_friend_search,
            "create-team-search-input" => &mut self.create_team_search,
            "create-team-name-input" => &mut self.create_team_name,
            "join-team-id-input" => &mut self.join_team_id,
            _ => return,
        };
        if *dest == value {
            return;
        }
        *dest = value;
        if key == "join-team-id-input" {
            self.store.team_lookup.clear();
        }
        if key == "add-friend-search-input" {
            self.store.friend_lookup.clear();
        }
        if key == "search-input"
            || (key == "message-search-input" && self.message_search.is_empty())
        {
            self.store.messages.clear_search();
        }
        if key.starts_with("login-") {
            if key == "login-mobile" {
                self.mobile_blurred = false;
            }
            if key == "login-sms-code" {
                self.sms_blurred = false;
            }
            self.login_error.clear();
        }
        cx.notify();
    }

    fn poll_native_controls(&mut self, cx: &mut Context<Self>) {
        if self.auto_login_pending
            && self.page == Page::Login
            && !self.login_busy
            && self.window_handle.is_some()
            && self.auto_login_ready
        {
            self.auto_login_pending = false;
            self.login(cx);
        }
        #[cfg(target_os = "macos")]
        if ui::targets::enabled() && self.window_handle.is_some() {
            let events = mac_accessibility::sync(ui::targets::snapshot(), |id| {
                self.text_inputs
                    .get(id)
                    .map(|input| input.read(cx).value().to_owned())
                    .unwrap_or_default()
            });
            for (target, value) in events {
                if let (Some(key), Some(text)) = (target.field, value) {
                    self.set_text_input_value(key, text, cx);
                } else if target.field.is_none() {
                    mac_accessibility::press(&target);
                }
            }
        }
    }

    fn clear_login_field(&mut self, field: LoginField, cx: &mut Context<Self>) {
        let id = match field {
            LoginField::AppKey => "login-app-key",
            LoginField::Account => "login-account",
            LoginField::Token => "login-token",
            LoginField::Mobile => "login-mobile",
            LoginField::SmsCode => "login-sms-code",
        };
        self.set_text_input_value(id, String::new(), cx);
        self.login_error.clear();
        cx.notify();
    }

    fn field_value(&self, field: LoginField) -> &str {
        match field {
            LoginField::AppKey => &self.app_key,
            LoginField::Account => &self.account,
            LoginField::Token => &self.token,
            LoginField::Mobile => &self.mobile,
            LoginField::SmsCode => &self.sms_code,
        }
    }

    fn handle_search_submit_key(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key == "enter"
            && !self.text_inputs["search-input"].read(cx).is_composing()
        {
            cx.stop_propagation();
            self.search_messages(true, cx);
        }
    }

    fn handle_message_search_submit_key(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key == "enter"
            && !self.text_inputs["message-search-input"]
                .read(cx)
                .is_composing()
        {
            cx.stop_propagation();
            self.search_messages(false, cx);
        }
    }

    fn handle_composer_submit_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key == "enter"
            && !event.keystroke.modifiers.shift
            && !self.text_inputs["message-composer"].read(cx).is_composing()
        {
            cx.stop_propagation();
            if self.mention_picker.is_some() {
                self.pick_mention(None, window, cx);
            } else {
                self.send_message(cx);
            }
        }
    }

    fn handle_global_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mods = event.keystroke.modifiers;
        if mods.platform && !mods.shift && !mods.alt && !mods.control {
            match event.keystroke.key.as_str() {
                "q" => {
                    cx.quit();
                    return;
                }
                "w" => {
                    if self.request_close(window, cx) {
                        cx.quit();
                    }
                    return;
                }
                _ => {}
            }
        }
        if self.close_keys(&event.keystroke.key, window, cx) {
            return;
        }
        if self.about.is_some() {
            if event.keystroke.key == "escape" {
                self.dismiss_about(window, cx);
            }
            cx.stop_propagation();
            return;
        }
        if event.keystroke.key == "tab" {
            if self
                .text_inputs
                .values()
                .any(|e| e.read(cx).focus_handle().is_focused(window) && e.read(cx).is_composing())
            {
                return;
            }
            cx.stop_propagation();
            // Do not allow Tab to reach an editor underneath an overlay.
            if let ChatLayer::Form(id) = self.chat_layer {
                window.focus(&self.text_inputs[id].read(cx).focus_handle());
                return;
            }
            let scope: &[&str] = if self.profile_open {
                &[
                    "profile-name",
                    "profile-mobile",
                    "profile-email",
                    "profile-sign",
                ]
            } else if self.chat_layer == ChatLayer::CardEditable {
                &["card-alias"]
            } else if self.chat_layer == ChatLayer::Dialog || self.settings_modal_open {
                return;
            } else if let Some(sheet) = self.chat_settings {
                match sheet {
                    Sheet::Main
                        if self
                            .store
                            .directory
                            .selected_team()
                            .is_some_and(|t| !t.is_discussion) =>
                    {
                        &["team-nick"]
                    }
                    Sheet::Info
                        if self
                            .store
                            .directory
                            .selected_team()
                            .is_some_and(|team| self.store.team_access(team).edit) =>
                    {
                        &["team-name", "team-intro", "team-announcement"]
                    }
                    Sheet::Members | Sheet::Transfer | Sheet::Invite | Sheet::Managers => {
                        &["team-member-account"]
                    }
                    _ => return,
                }
            } else if self.forward_source.is_some() {
                &["forward-search-input", "forward-comment-input"]
            } else if self.message_search_open {
                &["message-search-input"]
            } else if self.add_friend_modal_open {
                &["add-friend-search-input"]
            } else if self.join_team_modal_open {
                &["join-team-id-input"]
            } else if self.create_team_modal_open && self.create_discussion {
                &["create-team-search-input"]
            } else if self.create_team_modal_open {
                &["create-team-name-input", "create-team-search-input"]
            } else {
                &[]
            };
            let back = event.keystroke.modifiers.shift;
            if scope.is_empty() {
                if back {
                    window.focus_prev();
                } else {
                    window.focus_next();
                }
            } else {
                let index = scope.iter().position(|id| {
                    self.text_inputs[id]
                        .read(cx)
                        .focus_handle()
                        .is_focused(window)
                });
                let next = match index {
                    Some(i) if back => (i + scope.len() - 1) % scope.len(),
                    Some(i) => (i + 1) % scope.len(),
                    None if back => scope.len() - 1,
                    None => 0,
                };
                window.focus(&self.text_inputs[scope[next]].read(cx).focus_handle());
            }
            return;
        }
        if event.keystroke.key.as_str() != "escape" {
            return;
        }
        if self.confirm_action.is_some() {
            self.cancel_confirm(cx);
        } else if self.search_open {
            self.close_search(cx);
        } else if self.card.visible() {
            if self.card.menu {
                self.card.menu = false;
                cx.notify()
            } else {
                self.dismiss_card(cx)
            }
        } else if self.topic.dialog.is_some() {
            self.close_topic_dialog(cx);
        } else if self.robot.open {
            self.close_robot(cx);
        } else if self.preview_attachment.is_some() {
            self.close_preview(cx);
        } else if !self.transcripts.is_empty() {
            self.close_transcript(cx);
        } else if self.forward_source.is_some() {
            self.close_forward_modal(cx);
        } else if self.chat_settings.is_some() {
            self.back_from_settings(cx);
        } else if self.message_search_open {
            self.close_history(cx);
        } else if self.mention_picker.take().is_some() || self.chat_popup.take().is_some() {
            cx.notify();
        } else if self.conversation_group_dropdown_open {
            self.conversation_group_dropdown_open = false;
            cx.notify();
        } else if self.profile_open {
            if self.gender_open {
                self.gender_open = false;
                cx.notify();
            } else {
                self.cancel_profile(cx);
            }
        } else if self.settings_modal_open {
            self.settings_modal_open = false;
            cx.notify();
        } else if self.add_friend_modal_open {
            self.close_add_friend_modal(cx);
        } else if self.create_team_modal_open {
            self.close_create_team_modal(cx);
        } else if self.join_team_modal_open {
            self.close_join_team_modal(cx);
        } else if self.add_menu_open {
            self.add_menu_open = false;
            cx.notify();
        } else if self.language_open {
            self.language_open = false;
            cx.notify();
        } else if self.settings_menu_open {
            self.settings_menu_open = false;
            cx.notify();
        } else if self.store.messages.selecting() {
            self.store.messages.end_selection();
            cx.notify();
        } else if self.store.messages.picking() || self.store.messages.picked_filename().is_some() {
            self.store.messages.unpick_attachment();
            cx.notify();
        } else if !self.store.messages.composer_label().is_empty() {
            self.cancel_reply(cx);
        }
    }

    fn reload_cloud(&self, cx: &mut Context<Self>) {
        let revision = self.store.conversations.revision();
        self.run_request(
            cx,
            sdk::ConversationMode::Cloud.snapshot(),
            move |app, result, cx| match result {
                Ok(rows) => {
                    app.store.conversations.apply_snapshot(revision, rows);
                    app.refresh_presence(cx);
                }
                Err(_) => app.show_toast(
                    ToastKind::Error,
                    t("云端会话同步失败，请检查应用是否已开通云端会话"),
                    cx,
                ),
            },
        );
    }
    fn load_conversation_groups(&mut self, cx: &mut Context<Self>) {
        if self.store.conversations.mode() != sdk::ConversationMode::Cloud {
            return;
        }
        let revision = self.store.conversations.group_revision();
        self.run_request(
            cx,
            ConversationStore::load_groups(),
            move |app, result, cx| {
                if let Ok(groups) = result
                    && !app.store.conversations.replace_groups(revision, groups)
                {
                    app.load_conversation_groups(cx);
                }
            },
        );
    }

    fn select_group(&mut self, id: String, cx: &mut Context<Self>) {
        self.store.conversations.select_group(Some(id.clone()));
        let revision = self.store.conversations.group_revision();
        self.run_request(
            cx,
            ConversationStore::load_group_members(id.clone()),
            move |app, result, cx| {
                if app.store.conversations.selected_group() != Some(&id) {
                    return;
                }
                match result {
                    Ok(items) => {
                        if !app.store.conversations.accept_group_members(
                            id.clone(),
                            revision,
                            items,
                        ) {
                            app.select_group(id, cx);
                        }
                    }
                    Err(e) => app.show_toast(
                        ToastKind::Error,
                        tr_format!("分组成员同步失败：{e}", "Failed to sync group members: {e}"),
                        cx,
                    ),
                }
            },
        );
    }

    fn create_conversation_group(&mut self, cx: &mut Context<Self>) {
        let name = self.group_name.trim().to_owned();
        if name.is_empty() {
            self.show_toast(ToastKind::Info, t("请输入会话分组名称"), cx);
            return;
        }
        let ids = self
            .store
            .messages
            .selected()
            .map(str::to_owned)
            .into_iter()
            .collect();
        self.run_request(
            cx,
            ConversationStore::create_group(name, ids),
            |app, result, cx| match result {
                Ok((group, ids)) => {
                    app.set_text_input_value("group-name", "", cx);
                    if app.store.conversations.group_created(group, ids) {
                        app.show_toast(ToastKind::Success, t("会话分组已创建"), cx);
                    } else {
                        app.show_toast(ToastKind::Error, t("分组已创建，部分会话未能加入"), cx);
                    }
                }
                Err(e) => app.show_toast(
                    ToastKind::Error,
                    tr_format!(
                        "创建会话分组失败：{e}",
                        "Failed to create conversation group: {e}"
                    ),
                    cx,
                ),
            },
        );
    }

    fn delete_conversation_group(&mut self, id: String, cx: &mut Context<Self>) {
        self.run_request(
            cx,
            async move {
                let result = ConversationStore::delete_group(&id).await;
                (id, result)
            },
            |app, (id, result), cx| match result {
                Ok(()) => app.store.conversations.remove_group(&id),
                Err(e) => app.show_toast(
                    ToastKind::Error,
                    tr_format!(
                        "删除会话分组失败：{e}",
                        "Failed to delete conversation group: {e}"
                    ),
                    cx,
                ),
            },
        );
    }

    fn change_group_membership(&mut self, add: bool, cx: &mut Context<Self>) {
        let Some(group) = self.store.conversations.selected_group().map(str::to_owned) else {
            return;
        };
        let Some(chat) = self.store.messages.selected().map(str::to_owned) else {
            return;
        };
        self.run_request(
            cx,
            async move {
                let result = ConversationStore::update_membership(&group, &chat, add).await;
                (group, chat, result)
            },
            move |app, (group, chat, result), cx| match result {
                Ok(()) => app.store.conversations.set_membership(&group, chat, add),
                Err(e) => app.show_toast(
                    ToastKind::Error,
                    tr_format!(
                        "更新会话分组失败：{e}",
                        "Failed to update conversation group: {e}"
                    ),
                    cx,
                ),
            },
        );
    }

    fn remove_collection(&mut self, id: String, cx: &mut Context<Self>) {
        if let Some(change) = self.store.collections.remove(&id) {
            self.change_collection(change, cx);
        }
    }
    fn toggle_favorite_message(&mut self, id: String, cx: &mut Context<Self>) {
        if let Some(message) = self.store.messages.get(&id) {
            self.change_collection(self.store.favorite_change(message), cx);
        }
    }
    fn change_collection(&mut self, change: store::CollectionChange, cx: &mut Context<Self>) {
        self.run_request(cx, change.execute(), |app, result, cx| match result {
            Ok(update) => {
                let added = app.store.collections.apply(update);
                app.show_toast(
                    ToastKind::Success,
                    if added {
                        t("已收藏")
                    } else {
                        t("删除成功")
                    },
                    cx,
                );
            }
            Err(e) => app.show_toast(
                ToastKind::Error,
                tr_format!("收藏操作失败：{e}", "Collection update failed: {e}"),
                cx,
            ),
        });
    }
    fn sync_profile(&mut self, previous: &Profile, cx: &mut Context<Self>) {
        let saved = self.store.settings.profile().clone();
        if self.profile_name == previous.name && saved.name != previous.name {
            self.set_text_input_value("profile-name", saved.name, cx);
        }
        if self.profile_gender == previous.gender {
            self.profile_gender = saved.gender;
        }
        if self.profile_mobile == previous.mobile && saved.mobile != previous.mobile {
            self.set_text_input_value("profile-mobile", saved.mobile, cx);
        }
        if self.profile_email == previous.email && saved.email != previous.email {
            self.set_text_input_value("profile-email", saved.email, cx);
        }
        if self.profile_sign == previous.sign && saved.sign != previous.sign {
            self.set_text_input_value("profile-sign", saved.sign, cx);
        }
    }
    fn load_profile(&mut self, cx: &mut Context<Self>) {
        let revision = self.store.settings.profile_revision();
        self.run_request(
            cx,
            Profile::load(self.store.account().to_owned()),
            move |app, result, cx| {
                if revision == app.store.settings.profile_revision()
                    && let Ok(Some(user)) = result
                {
                    let previous = app.store.settings.profile().clone();
                    app.store.settings.update_user(user);
                    app.sync_profile(&previous, cx);
                }
            },
        );
    }
    fn set_friend_alias(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.store.directory.selected().map(str::to_owned) else {
            return;
        };
        if self.store.directory.friend(&id).is_none() {
            return;
        }
        let alias = self.friend_alias.trim().to_owned();
        self.run_request(
            cx,
            async move {
                let result = ContactStore::save_alias(&id, &alias).await;
                (id, alias, result)
            },
            |app, (id, alias, result), cx| match result {
                Ok(()) => {
                    app.store.set_alias(&id, alias);
                    app.load_contacts_after_login(cx);
                    app.show_toast(ToastKind::Success, t("备注已保存"), cx);
                }
                Err(e) => app.show_toast(
                    ToastKind::Error,
                    tr_format!("更新好友备注失败：{e}", "Failed to update alias: {e}"),
                    cx,
                ),
            },
        );
    }

    fn update_selected_team(&mut self, cx: &mut Context<Self>) {
        let Some(team) = self.store.directory.selected_team().cloned() else {
            return;
        };
        if self.team_busy {
            return;
        }
        if self.team_name.is_empty() {
            self.show_toast(ToastKind::Info, t("群名称不能为空"), cx);
            return;
        }
        self.team_busy = true;
        let request = ContactStore::save_team(
            team,
            self.team_name.clone(),
            self.team_intro.trim().into(),
            self.team_announcement.trim().into(),
            self.team_avatar.clone(),
        );
        self.run_request(cx, request, |app, result, cx| {
            app.team_busy = false;
            match result {
                Ok(team) => {
                    if app.store.directory.rows().iter().any(|r| {
                        r.team.as_ref().is_some_and(|t| {
                            t.team_id == team.team_id && t.update_time <= team.update_time
                        })
                    }) {
                        app.store.directory.upsert(ContactRow::from_team(&team));
                        app.store.sync_contact_titles();
                    }
                    if app.store.directory.selected() == Some(&team.team_id) {
                        app.show_toast(ToastKind::Success, t("群资料已更新"), cx);
                    }
                }
                Err(e) => app.show_toast(
                    ToastKind::Error,
                    tr_format!("更新群资料失败：{e}", "Failed to update team: {e}"),
                    cx,
                ),
            }
        });
    }

    fn change_member(&mut self, action: MemberAction, cx: &mut Context<Self>) {
        if self.team_busy {
            return;
        }
        let value = match action {
            MemberAction::Invite => &self.team_member_account,
            MemberAction::SetNick => &self.team_nick,
        };
        let Some(request) = self.store.directory.member_request(value, action) else {
            return;
        };
        self.team_busy = true;
        self.run_request(
            cx,
            async move {
                let result = request.execute().await;
                (request, result)
            },
            |app, (request, result), cx| {
                app.team_busy = false;
                if app.store.directory.selected() != Some(&request.team) {
                    return;
                }
                match result {
                    Ok(()) => {
                        if matches!(request.action, MemberAction::Invite)
                            && app.team_member_account.trim() == request.value
                        {
                            app.set_text_input_value("team-member-account", "", cx);
                        }
                        app.load_team_members(request.team, cx);
                        let label = match request.action {
                            MemberAction::Invite => t("已发送群邀请"),
                            MemberAction::SetNick => t("我的群昵称已更新"),
                        };
                        app.show_toast(ToastKind::Success, label, cx);
                    }
                    Err(e) => app.show_toast(
                        ToastKind::Error,
                        tr_format!("群成员操作失败：{e}", "Member operation failed: {e}"),
                        cx,
                    ),
                }
            },
        );
    }

    fn toggle_team_member_role(&mut self, cx: &mut Context<Self>) {
        if !self.store.settings.preferences.team_managers {
            return;
        }
        let id = self.team_member_account.trim().to_owned();
        if let Some(member) = self
            .store
            .directory
            .members()
            .iter()
            .find(|m| m.account_id == id)
        {
            self.confirm_team_action(
                TeamAction::SetManager(id, member.member_role != Some(TeamMemberRole::Manager)),
                cx,
            );
        }
    }

    fn accept_profile(&mut self, profile: sdk::SavedLogin, cx: &mut Context<Self>) {
        if !cfg!(test) {
            if !self.remember_login {
                sdk::clear_saved_login(&sdk::data_dir());
            } else if let Err(error) = sdk::save_login(&sdk::data_dir(), &profile) {
                self.status = tr_format!(
                    "已连接 · 登录缓存保存失败：{error}",
                    "Connected · Could not save login: {error}"
                );
            }
        }
        self.set_text_input_value("login-app-key", profile.app_key, cx);
        self.set_text_input_value("login-account", profile.account, cx);
        self.set_text_input_value("login-mobile", profile.mobile, cx);
        self.set_token_visible(false, cx);
        self.set_text_input_value("login-token", "", cx);
        self.mobile_blurred = false;
        self.sms_blurred = false;
        self.set_text_input_value("login-sms-code", "", cx);
    }

    fn apply_login_result(
        &mut self,
        result: sdk::LoginResult,
        profile: sdk::SavedLogin,
        cx: &mut Context<Self>,
    ) {
        self.sdk_initialized = true;
        self.login_busy = false;
        self.status = t("已连接").to_owned();
        self.accept_profile(profile, cx);
        self.page = Page::Conversations;
        self.active_tab = MainTab::Conversations;
        if let Some(warning) = &result.warning {
            self.show_toast(ToastKind::Error, warning.clone(), cx);
        }
        self.store.login(result);
        self.authorize_notifications(false, cx);
        self.start_event_streams(cx);
        self.refresh_presence(cx);
        self.load_robots(cx);
        if self.store.conversations.mode() == sdk::ConversationMode::Cloud {
            // The initial cloud sync may finish between login and subscription.
            self.reload_cloud(cx);
        }
        self.load_user_settings(cx);
        self.load_profile(cx);
        self.load_collections(false, cx);
        self.load_conversation_groups(cx);
        self.load_contacts_after_login(cx);
        cx.notify();
    }

    fn load_contacts_after_login(&mut self, cx: &mut Context<Self>) {
        let account = self.store.account().to_owned();
        let revision = self.store.directory.begin_refresh();
        let weak = self.session_handle(cx);
        cx.spawn(async move |_, cx| {
            let mut snapshot = sdk::load_contacts(&account).await;
            weak.update(cx, |app, cx| {
                let warning = snapshot.warning.take();
                if app.store.directory.apply_snapshot(revision, snapshot) {
                    if app.page == Page::Contacts && app.contact_section == ContactSection::Requests
                    {
                        app.mark_requests_read(cx);
                    }
                    app.store.sync_contact_titles();
                    app.refresh_presence(cx);
                    app.update_chat_placeholder(cx);
                    if let Some(warning) = warning {
                        app.status = tr_format!("已连接 · {warning}", "Connected · {warning}");
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn start_sms_countdown(&mut self, cx: &mut Context<Self>) {
        self.sms.sent(std::time::Instant::now());
        cx.spawn(async move |app, cx| {
            loop {
                smol::Timer::after(Duration::from_secs(1)).await;
                if !app
                    .update(cx, |app, cx| {
                        if app.page == Page::Login {
                            cx.notify()
                        }
                        app.sms_remaining() > 0
                    })
                    .unwrap_or(false)
                {
                    break;
                }
            }
        })
        .detach();
    }
    fn sms_remaining(&self) -> u32 {
        self.sms.remaining(std::time::Instant::now())
    }

    fn request_sms_code(&mut self, cx: &mut Context<Self>) {
        if self.login_busy || self.sms_remaining() > 0 {
            return;
        }
        if self.app_key.trim().is_empty() {
            self.login_error = t("请填写 App Key").to_owned();
            cx.notify();
            return;
        }
        if !store::SmsStore::valid_mobile(&self.mobile) {
            self.login_error = t("请输入正确的手机号").to_owned();
            cx.notify();
            return;
        }
        if self.sms_api_base_url.trim().is_empty() {
            self.login_error = t("请配置短信接口地址，或设置 NIM_SMS_API_BASE_URL").to_owned();
            cx.notify();
            return;
        }
        self.login_error.clear();
        self.login_busy = true;
        self.status = t("正在发送验证码…").to_owned();
        let app_key = self.app_key.trim().to_owned();
        let base_url = self.sms_api_base_url.trim().to_owned();
        let mobile = self.mobile.trim().to_owned();
        let weak = self.session_handle(cx);
        cx.notify();
        let request = cx
            .background_executor()
            .spawn(sdk::send_login_sms_code(app_key, base_url, mobile));
        cx.spawn(async move |_, cx| {
            let result = request.await;
            weak.update(cx, |app, cx| {
                app.login_busy = false;
                match result {
                    Ok(()) => {
                        app.status = t("验证码已发送").to_owned();
                        app.start_sms_countdown(cx);
                    }
                    Err(error) => {
                        app.login_error = error;
                        app.status = t("验证码发送失败").to_owned();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn login_by_sms_code(&mut self, cx: &mut Context<Self>) {
        if self.login_busy {
            return;
        }
        if self.app_key.trim().is_empty() {
            self.login_error = t("请填写 App Key").to_owned();
            cx.notify();
            return;
        }
        if !store::SmsStore::valid_mobile(&self.mobile)
            || !store::SmsStore::valid_code(&self.sms_code)
        {
            self.login_error = t("请填写手机号和短信验证码").to_owned();
            cx.notify();
            return;
        }
        if self.sms_api_base_url.trim().is_empty() {
            self.login_error = t("请配置短信接口地址，或设置 NIM_SMS_API_BASE_URL").to_owned();
            cx.notify();
            return;
        }
        self.login_error.clear();
        self.login_busy = true;
        self.status = t("正在验证短信验证码…").to_owned();
        let app_key = self.app_key.trim().to_owned();
        let base_url = self.sms_api_base_url.trim().to_owned();
        let mobile = self.mobile.trim().to_owned();
        let sms_code = self.sms_code.trim().to_owned();
        let data_dir = sdk::data_dir();
        let weak = self.session_handle(cx);
        cx.notify();
        let verification = cx
            .background_executor()
            .spawn(sdk::login_register_by_sms_code(
                app_key.clone(),
                base_url,
                mobile.clone(),
                sms_code,
            ));
        cx.spawn(async move |_, cx| {
            let result = async {
                let credentials = verification.await?;
                let profile = sdk::SavedLogin {
                    app_key,
                    account: credentials.account,
                    token: credentials.token,
                    mobile,
                };
                let result = profile.sign_in(data_dir).await?;
                Ok::<_, String>((result, profile))
            }
            .await;
            weak.update(cx, |app, cx| match result {
                Ok((result, profile)) => app.apply_login_result(result, profile, cx),
                Err(error) => {
                    app.login_busy = false;
                    app.status = t("登录失败").to_owned();
                    app.login_error = error;
                    cx.notify();
                }
            });
            // AsyncApp::notify marks the entity dirty, while GPUI 0.2.2 does
            // not always schedule the root window when the update follows a
            // native SDK callback. Refreshing the window here makes the login
            // transition deterministic without activating the application.
            let _ = cx.refresh();
        })
        .detach();
    }

    fn can_submit_login(&self) -> bool {
        if self.login_busy || self.app_key.trim().is_empty() {
            return false;
        }
        match self.login_mode {
            LoginMode::Token => !self.account.trim().is_empty() && !self.token.trim().is_empty(),
            LoginMode::Sms => {
                !self.sms_api_base_url.trim().is_empty()
                    && store::SmsStore::valid_mobile(&self.mobile)
                    && store::SmsStore::valid_code(&self.sms_code)
            }
        }
    }

    fn can_request_sms(&self) -> bool {
        !self.login_busy
            && self.sms_remaining() == 0
            && !self.app_key.trim().is_empty()
            && store::SmsStore::valid_mobile(&self.mobile)
            && !self.sms_api_base_url.trim().is_empty()
    }

    fn submitted_profile(&self) -> sdk::SavedLogin {
        sdk::SavedLogin {
            app_key: self.app_key.trim().into(),
            account: self.account.trim().into(),
            token: self.token.trim().into(),
            mobile: self.mobile.clone(),
        }
    }

    fn login(&mut self, cx: &mut Context<Self>) {
        if self.login_busy {
            return;
        }
        if self.app_key.trim().is_empty()
            || self.account.trim().is_empty()
            || self.token.trim().is_empty()
        {
            self.login_error = t("请填写 App Key、账号和 Token").to_owned();
            cx.notify();
            return;
        }
        self.login_error.clear();
        self.login_busy = true;
        cx.notify();
        self.status = t("正在连接云信…").to_owned();
        let profile = self.submitted_profile();
        let data_dir = sdk::data_dir();
        let weak = self.session_handle(cx);
        let window_handle = self.window_handle;
        cx.spawn(async move |_, cx| {
            let result = profile.sign_in(data_dir).await;
            weak.update(cx, |app, cx| match result {
                Ok(result) => app.apply_login_result(result, profile, cx),
                Err(error) => {
                    app.login_busy = false;
                    app.status = t("连接失败").to_owned();
                    app.login_error = error;
                    cx.notify();
                }
            });
            let _ = cx.refresh();
            if let Some(window) = window_handle {
                let result = window.update(cx, |root_view, window, cx| {
                    if let Ok(view) = root_view.downcast::<ImKitApp>() {
                        view.update(cx, |_, cx| cx.notify());
                    }
                    window.refresh();
                });
                let _ = result;
            }
        })
        .detach();
    }

    fn load_user_settings(&mut self, cx: &mut Context<Self>) {
        self.load_block_list(cx);
        for key in [Setting::MobilePush, Setting::DoNotDisturb] {
            self.run_request(cx, key.load(), move |app, result, _| match result {
                Ok(value) => app.store.settings.initialize(key, value),
                Err(e) => app.status = tr_format!("设置同步失败：{e}", "Settings sync failed: {e}"),
            });
        }
    }

    fn load_block_list(&mut self, cx: &mut Context<Self>) {
        let revision = self.store.directory.block_revision();
        self.run_request(
            cx,
            store::ContactStore::load_block_list(),
            move |app, result, cx| match result {
                Ok(items) if revision == app.store.directory.block_revision() => {
                    app.store.directory.accept_block_list(revision, items);
                }
                Ok(_) => app.load_block_list(cx),
                Err(e) => {
                    app.status = tr_format!(
                        "黑名单同步失败：{e}",
                        "Failed to sync blocked contacts: {e}"
                    )
                }
            },
        );
    }

    fn toggle_setting(&mut self, key: Setting, cx: &mut Context<Self>) {
        let Some(next) = self.store.settings.begin_toggle(key) else {
            return;
        };
        self.run_request(cx, key.save(next), move |app, result, cx| {
            app.store
                .settings
                .finish_toggle(key, result.as_ref().ok().map(|_| next));
            if let Err(e) = result {
                app.show_toast(
                    ToastKind::Error,
                    tr_format!("更新设置失败：{e}", "Failed to update settings: {e}"),
                    cx,
                );
            }
        });
        cx.notify();
    }

    fn change_block(&mut self, id: String, blocked: bool, cx: &mut Context<Self>) {
        self.run_request(
            cx,
            async move {
                let result = store::ContactStore::change_block(&id, blocked).await;
                (id, result)
            },
            move |app, (id, result), cx| match result {
                Ok(()) => {
                    app.store.directory.set_blocked(id, blocked);
                    app.show_toast(
                        ToastKind::Success,
                        if blocked {
                            t("已加入黑名单")
                        } else {
                            t("已移出黑名单")
                        },
                        cx,
                    );
                }
                Err(e) => app.show_toast(
                    ToastKind::Error,
                    tr_format!(
                        "更新黑名单失败：{e}",
                        "Failed to update blocked contacts: {e}"
                    ),
                    cx,
                ),
            },
        );
    }

    fn unblock_account(&mut self, id: String, cx: &mut Context<Self>) {
        self.change_block(id, false, cx);
    }

    fn start_event_streams(&mut self, cx: &mut Context<Self>) {
        use store::events::Effect;
        let mut stream = store::events::subscribe(self.store.conversations.mode());
        if let Ok(status) = nim::Client::login_service().and_then(|s| s.get_connect_status()) {
            self.store.connection = status;
        }
        let weak = self.session_handle(cx);
        self.subscriptions = Some(cx.spawn(async move |_, cx| {
            while let Some(event) = stream.next().await {
                weak.update(cx, |app, cx| {
                    let profile = matches!(event, Ok(store::events::Event::User(_)))
                        .then(|| app.store.settings.profile().clone());
                    let update_contacts = matches!(
                        &event,
                        Ok(store::events::Event::Conversation(_)
                            | store::events::Event::Cloud(_)
                            | store::events::Event::Friend(_)
                            | store::events::Event::Team(_))
                    );
                    let changed_receipt = match (&app.chat_popup, &event) {
                        (Some((ChatPopup::Receipt(id),_)),Ok(store::events::Event::Message(e))) if matches!(e.as_ref(), nim::MessageEvent::ReceiveTeamMessageReadReceipts(items) if items.iter().any(|r| &r.message_client_id == id && Some(r.conversation_id.as_str())==app.store.messages.selected()))=>Some(id.clone()),
                        _=>None,
                    };
                    let label = app.store.messages.composer_label().to_owned();
                    let summary = match &event {
                        Ok(store::events::Event::Topic(e)) => match e.as_ref() {
                            nim::TopicEvent::TopicAdded(t) | nim::TopicEvent::TopicUpdated(t) => {
                                Some(t.clone())
                            }
                            _ => None,
                        },
                        _ => None,
                    };
                    let was_first = app
                        .store
                        .messages
                        .current_topic()
                        .is_some_and(|r| r.first().is_some());
                    if let Ok(event) = &event {
                        app.notify_incoming(event, cx);
                    }
                    match event {
                        Ok(event) => match app.store.apply(event) {
                            Effect::KickedOffline => {
                                let generation = app.store.session();
                                let view = cx.entity().downgrade();
                                cx.defer(move |cx| {
                                    let _ = view.update(cx, |app, cx| {
                                        if app.store.session() == generation {
                                            app.handle_kicked_offline(cx);
                                        }
                                    });
                                });
                                return;
                            }
                            Effect::Reconnected => {
                                app.load_contacts_after_login(cx);
                                app.refresh_presence(cx);
                                if app.store.conversations.mode() == sdk::ConversationMode::Cloud {
                                    app.reload_cloud(cx);
                                    app.load_conversation_groups(cx);
                                }
                                if app.store.messages.topic_mode() {
                                    app.load_topics(false, cx);
                                }
                                app.acknowledge_messages(cx);
                            }
                            Effect::ReloadCloud => {
                                app.reload_cloud(cx);
                                app.load_conversation_groups(cx);
                            }
                            Effect::CloudSyncFailed => {
                                app.show_toast(ToastKind::Error, t("云端会话同步失败"), cx)
                            }
                            Effect::ClearComposer => app.close_deleted_chat(cx),
                            Effect::RefreshDirectory => app.load_contacts_after_login(cx),
                            Effect::RemoveExitNotices(ids) => {
                                for chat in ids {app.remove_departed_conversation(chat,true,cx);}
                            }
                            Effect::TeamRemoved(removal) => {
                                app.finish_team_removal(removal,cx);
                                app.load_contacts_after_login(cx);
                            }
                            Effect::RefreshRoster => app.load_roster(cx),
                            Effect::RefreshMembers => {
                                if let Some(id) = app.store.directory.selected().map(str::to_owned)
                                {
                                    app.load_team_members(id, cx)
                                }
                            }
                            Effect::Recall => app.schedule_recall_expiry(cx),
                            Effect::ReadSelected => {
                                app.on_incoming_message(cx);
                            }
                            _ => {}
                        },
                        Err(e) => app.status = tr_format!("事件同步失败：{e}", "Event sync failed: {e}"),
                    }
                    if let Some(id) = changed_receipt {
                        app.load_receipt(&id,cx);
                    }
                    if let Some(topic) = summary {
                        app.load_topic_summary(topic, cx);
                        if was_first
                            && app
                                .store
                                .messages
                                .current_topic()
                                .is_some_and(|r| r.first().is_none())
                        {
                            app.load_topic_history(cx);
                        }
                    }
                    if let Some(profile) = profile {
                        app.sync_profile(&profile, cx);
                    }
                    if update_contacts {
                        app.refresh_presence(cx);
                        app.update_chat_placeholder(cx);
                    }
                    if label != app.store.messages.composer_label() {
                        app.sync_composer(cx);
                    }
                    cx.notify();
                });
            }
        }));
    }

    fn sync_composer(&mut self, cx: &mut Context<Self>) {
        let value = self.store.messages.draft();
        if self.text_inputs["message-composer"].read(cx).value() != value {
            self.set_text_input_value("message-composer", value.to_owned(), cx);
        }
    }

    fn edit_message(&mut self, message_id: String, cx: &mut Context<Self>) {
        if self.store.messages.edit(&message_id) {
            self.sync_composer(cx);
        } else {
            self.show_toast(ToastKind::Info, t("只有自己发送的文本消息可以编辑"), cx);
        }
        cx.notify();
    }

    fn reply_to_message(&mut self, message_id: String, cx: &mut Context<Self>) {
        if self.store.begin_reply(&message_id) {
            self.sync_composer(cx);
        } else {
            self.show_toast(ToastKind::Info, t("该消息无法回复"), cx);
        }
        cx.notify();
    }

    fn cancel_reply(&mut self, cx: &mut Context<Self>) {
        self.store.messages.cancel_composition();
        self.sync_composer(cx);
        cx.notify();
    }

    fn schedule_recall_expiry(&mut self, cx: &mut Context<Self>) {
        if !self.recall_timer_pending
            && let Some(delay) = self.store.messages.next_recall_expiry()
        {
            self.recall_timer_pending = true;
            self.run_request(cx, smol::Timer::after(delay), |app, _, cx| {
                app.recall_timer_pending = false;
                app.store.messages.expire_recalls();
                app.schedule_recall_expiry(cx);
            });
        }
    }

    fn apply_message_action(
        &mut self,
        id: String,
        action: store::MessageAction,
        cx: &mut Context<Self>,
    ) {
        let account = self.store.account().to_owned();
        if matches!(action, store::MessageAction::Revoke)
            && self
                .store
                .messages
                .get(&id)
                .is_some_and(|row| row.recall_expired())
        {
            self.show_toast(ToastKind::Info, t("已超过时间无法撤回"), cx);
            return;
        }
        if matches!(action, store::MessageAction::Delete) && self.store.messages.cancelled_file(&id)
        {
            if let Some(chat) = self.store.messages.selected().map(str::to_owned) {
                self.store.messages.delete(&chat, &id);
            }
            cx.notify();
            return;
        }
        let preview = self
            .store
            .messages
            .get(&id)
            .map(|m| (m.source.conversation_id.clone(), m.timestamp));
        let Some(request) = self.store.messages.action(&id, action, &account) else {
            return;
        };
        self.run_request(
            cx,
            async move {
                let result = request.execute().await;
                (request, result)
            },
            move |app, (request, result), cx| {
                app.store.messages.finish_action(request, result.is_ok());
                match result {
                    Ok(()) => {
                        app.sync_composer(cx);
                        if matches!(action, store::MessageAction::Revoke)
                            && let Some((chat, time)) = preview
                        {
                            app.store.conversations.recall_preview(&chat, &id, time);
                            app.schedule_recall_expiry(cx);
                        }
                        if matches!(action, store::MessageAction::Read) {
                            app.show_toast(ToastKind::Success, t("已发送已读回执"), cx);
                        }
                    }
                    Err(e) => app.show_toast(
                        ToastKind::Error,
                        tr_format!("消息操作失败：{e}", "Message operation failed: {e}"),
                        cx,
                    ),
                }
            },
        );
        cx.notify();
    }

    fn mark_requests_read(&mut self, cx: &mut Context<Self>) {
        if !self.sdk_initialized && !cfg!(test) {
            return;
        }
        let me = self.store.account().to_owned();
        if self.sdk_initialized {
            for (kind, ids) in self.store.directory.begin_request_names() {
                self.run_request(
                    cx,
                    async move {
                        let teams = match nim::Client::team_service() {
                            Ok(service) => service
                                .get_team_info_by_ids(&ids, kind)
                                .await
                                .unwrap_or_default(),
                            Err(_) => Vec::new(),
                        };
                        (ids, teams)
                    },
                    |app, (ids, teams), _| app.store.directory.finish_request_names(&ids, teams),
                );
            }
        }
        let Some(batch) = self.store.directory.begin_request_reads(&me) else {
            return;
        };
        #[cfg(test)]
        if !self.sdk_initialized {
            let count = batch.record_count();
            self.store
                .directory
                .finish_request_reads(batch, &vec![true; count]);
            return;
        }
        self.run_request(
            cx,
            async move {
                let outcomes = batch.execute().await;
                (batch, outcomes)
            },
            |app, (batch, outcomes), _| {
                app.store.directory.finish_request_reads(batch, &outcomes);
            },
        );
    }

    fn select_contact_section(&mut self, section: ContactSection, cx: &mut Context<Self>) {
        self.contact_section = section;
        if section == ContactSection::Requests {
            self.mark_requests_read(cx);
        }
        if section == ContactSection::Robots {
            self.load_robots(cx);
        }
        self.store.directory.select(None);
        self.set_text_input_value("contact-search-input", "", cx);
        self.friend_alias.clear();
        self.team_name.clear();
        self.team_intro.clear();
        self.team_announcement.clear();
        if !matches!(section, ContactSection::None) && self.sdk_initialized {
            // Relationship data can arrive just after the login callback. Refresh when
            // entering a contact section so verification messages and new friends are
            // visible even if the native event stream was delivered before the first
            // frame rendered.
            self.load_contacts_after_login(cx);
        }
        cx.notify();
    }

    fn select_contact(&mut self, id: String, cx: &mut Context<Self>) {
        self.store.directory.select(Some(id.clone()));
        self.team_avatar = None;
        self.team_selection.clear();
        self.initial_managers.clear();
        self.set_text_input_value("team-member-account", "", cx);
        self.set_text_input_value("team-nick", "", cx);
        if let Some(contact) = self
            .store
            .directory
            .rows()
            .iter()
            .find(|c| c.id == id && (self.chat_settings.is_none() || c.team.is_some()))
            .cloned()
        {
            if let Some(team) = contact.team {
                self.set_text_input_value("team-name", team.name, cx);
                self.set_text_input_value("team-intro", team.intro.unwrap_or_default(), cx);
                self.set_text_input_value(
                    "team-announcement",
                    team.announcement.unwrap_or_default(),
                    cx,
                );
                if self.sdk_initialized {
                    self.load_team_members(id, cx);
                }
            } else if contact.kind == "机器人" {
                let account = self.store.account().to_owned();
                if !cfg!(test)
                    && self
                        .store
                        .ai
                        .restore(&sdk::data_dir(), &self.app_key, &account, &id)
                        .is_err()
                {
                    self.show_toast(ToastKind::Info, t("无法读取数字人历史，保留原文件"), cx);
                }
                self.set_text_input_value("ai-prompt", self.store.ai.draft(&id).to_owned(), cx);
                self.bot_scroll.scroll_to_bottom();
            } else if contact.kind == "好友" {
                self.set_text_input_value("friend-alias", contact.alias, cx);
            }
        }
        cx.notify();
    }

    fn load_team_members(&mut self, team_id: String, cx: &mut Context<Self>) {
        let Some(kind) = self.store.directory.selected_team().map(|t| t.team_type) else {
            return;
        };
        let revision = self.store.directory.begin_members();
        let weak = self.session_handle(cx);
        cx.spawn(async move |_, cx| {
            let result = sdk::group_members(&team_id, kind).await;
            weak.update(cx, |app, cx| {
                if !app.store.directory.accepts_members(&team_id, revision) {
                    return;
                }
                match result {
                    Ok(members) => app.accept_members(&team_id, revision, members, cx),
                    Err(e) => app.show_toast(
                        ToastKind::Error,
                        tr_format!("群成员同步失败：{e}", "Failed to sync team members: {e}"),
                        cx,
                    ),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn finish_team_removal(&mut self, removal: store::events::TeamRemoval, cx: &mut Context<Self>) {
        if removal.close {
            self.close_deleted_chat(cx);
        }
        if removal.delete {
            self.remove_departed_conversation(removal.chat, false, cx);
        }
    }

    fn remove_departed_conversation(
        &self,
        chat: String,
        notice_only: bool,
        cx: &mut Context<Self>,
    ) {
        let mode = self.store.conversations.mode();
        self.run_request(
            cx,
            async move {
                let result = ConversationStore::remove_departed(mode, &chat, notice_only).await;
                (chat, result)
            },
            |app, (chat, result), cx| {
                if result.is_err() && app.store.conversations.has_departed(&chat) {
                    app.show_toast(ToastKind::Error, t("移除群会话失败"), cx);
                }
            },
        );
    }

    fn leave_selected_team(&mut self, cx: &mut Context<Self>) {
        let Some(team) = self.store.directory.selected_team() else {
            return;
        };
        let id = team.team_id.clone();
        let kind = team.team_type;
        self.run_request(
            cx,
            async move {
                let result = ContactStore::leave_team(&id, kind).await;
                (id, result)
            },
            move |app, (id, result), cx| match result {
                Ok(()) => {
                    let removal = app.store.remove_team(&id, kind);
                    app.finish_team_removal(removal, cx);
                    app.show_toast(ToastKind::Success, t("已退出群组"), cx);
                }
                Err(e) => app.show_toast(
                    ToastKind::Error,
                    tr_format!("退出群组失败：{e}", "Failed to leave team: {e}"),
                    cx,
                ),
            },
        );
    }

    fn open_contact_chat(&mut self, account_id: String, title: String, cx: &mut Context<Self>) {
        let id = p2p_conversation_id(self.store.account(), &account_id);
        self.open_chat(id, account_id, title, cx);
    }

    fn open_chat(
        &mut self,
        conversation_id: String,
        account_id: String,
        title: String,
        cx: &mut Context<Self>,
    ) {
        self.store.conversations.select_group(None);
        self.set_text_input_value("search-input", "", cx);
        if self
            .store
            .conversations
            .rows()
            .iter()
            .any(|item| item.id == conversation_id)
        {
            self.page = Page::Conversations;
            self.active_tab = MainTab::Conversations;
            self.select_conversation(conversation_id, cx);
            return;
        }
        let mode = self.store.conversations.mode();
        self.run_request(
            cx,
            async move { ConversationStore::open(mode,&conversation_id, &account_id, title).await },
            |app, result, cx| match result {
                Ok(row) => {
                    let id = row.id.clone();
                    app.store.conversations.upsert(row);
                    app.page = Page::Conversations;
                    app.active_tab = MainTab::Conversations;
                    app.select_conversation(id, cx);
                }
                Err(e) => app.show_toast(ToastKind::Error, tr_format!("打开会话失败：{e}", "Failed to open chat: {e}"), cx),
            },
        );
    }

    fn close_deleted_chat(&mut self, cx: &mut Context<Self>) {
        self.reset_chat_view(cx);
        self.sync_composer(cx);
        self.text_inputs["message-composer"]
            .clone()
            .update(cx, |input, _| input.clear_edits());
        self.close_forward_modal(cx);
        self.transcript_revision += 1;
        self.transcripts.clear();
        self.close_preview(cx);
        if matches!(self.confirm_action, Some(ConfirmAction::DeleteSelection(_))) {
            self.confirm_action = None;
        }
    }

    fn reset_chat_view(&mut self, cx: &mut Context<Self>) {
        self.stop_playback();
        self.chat_settings = None;
        self.mention_picker = None;
        self.hovered_message = None;
        self.chat_popup = None;
        self.reading_position = None;
        self.unread_below = false;
        self.jump_revision += 1;
        self.highlighted = None;
        self.jumped = false;
        self.message_search_open = false;
        self.message_search.clear();
        self.set_text_input_value("message-search-input", String::new(), cx);
        self.store.messages.clear_search();
    }

    fn select_conversation(&mut self, id: String, cx: &mut Context<Self>) {
        if self.store.messages.selected() != Some(&id) {
            self.stranger_dismissed = false;
            self.text_inputs["message-composer"]
                .clone()
                .update(cx, |editor, _| editor.clear_edits());
        }
        if self.store.robots.for_chat(&id).is_some() {
            self.reset_chat_view(cx);
            self.enter_topics(id, cx);
            cx.notify();
            return;
        }
        self.store.messages.select(id.clone());
        let read = self.store.conversations.peer_read_time(&id);
        if read > 0 {
            self.store.messages.mark_peer_read(read);
        }
        self.refresh_presence(cx);
        self.update_chat_placeholder(cx);
        self.sync_composer(cx);
        self.reset_chat_view(cx);
        if self.sdk_initialized {
            self.mark_selected_conversation_read(cx);
            self.load_messages(id, cx);
            self.load_roster(cx);
        }
        cx.notify();
    }

    fn load_messages(&mut self, id: String, cx: &mut Context<Self>) {
        if self.store.messages.topic_mode() {
            self.load_topic_history(cx);
            return;
        }
        let jump = self.jump_revision;
        let revision = self.store.messages.revision();
        self.run_request(
            cx,
            store::MessageStore::history(id),
            move |app, result, cx| {
                if revision != app.store.messages.revision() {
                    return;
                }
                match result {
                    Ok(messages) => {
                        app.store.messages.accept_latest(revision, messages);
                        if jump == app.jump_revision {
                            app.message_scroll.scroll_to_bottom();
                            app.acknowledge_messages(cx);
                        }
                        app.load_message_interactions(cx);
                    }
                    Err(e) => app.show_toast(
                        ToastKind::Error,
                        tr_format!("加载历史消息失败：{e}", "Failed to load history: {e}"),
                        cx,
                    ),
                }
            },
        );
    }

    fn load_message_interactions(&mut self, cx: &mut Context<Self>) {
        let Some(request) = self.store.messages.interactions() else {
            return;
        };
        self.run_request(
            cx,
            async move {
                let result = request.load().await;
                (request, result)
            },
            |app, (request, result), cx| {
                if !request.is_current(&app.store.messages) {
                    return;
                }
                if let Ok(snapshot) = result {
                    // Reaction chips can change the height of previously loaded
                    // messages above the viewport, even after pagination finished.
                    if app.page == Page::Conversations && app.reading_position.is_none() {
                        if app.near_latest() && !app.jumped && !app.unread_below {
                            app.message_scroll.scroll_to_bottom();
                        } else {
                            app.reading_position = app.current_reading_position();
                        }
                    }
                    if !app.store.messages.accept_interactions(request, snapshot) {
                        app.load_message_interactions(cx);
                    }
                }
            },
        );
    }

    fn search_messages(&mut self, global: bool, cx: &mut Context<Self>) {
        self.history_scroll.set_offset(Default::default());
        let keyword = if global {
            &self.search
        } else {
            &self.message_search
        };
        let Some(request) = self.store.begin_search(keyword, global) else {
            cx.notify();
            return;
        };

        self.run_request(
            cx,
            async move {
                let result = request.execute().await;
                (request, result)
            },
            |app, (request, result), _| app.store.messages.finish_search(request, result),
        );
        cx.notify();
    }

    fn clear_message_search(&mut self, cx: &mut Context<Self>) {
        self.set_text_input_value("message-search-input", "", cx);
        self.store.messages.clear_search();
        cx.notify();
    }

    fn cancel_upload(&mut self, cx: &mut Context<Self>) {
        let Some(request) = self.store.messages.cancel_upload() else {
            return;
        };
        self.run_request(
            cx,
            async move {
                let result = request.execute().await;
                (request, result)
            },
            |app, (request, result), cx| {
                if let Err(e) = result
                    && app.store.messages.cancel_failed(request)
                {
                    app.show_toast(
                        ToastKind::Error,
                        tr_format!("取消上传失败：{e}", "Failed to cancel upload: {e}"),
                        cx,
                    );
                }
            },
        );
        cx.notify();
    }

    fn send_message(&mut self, cx: &mut Context<Self>) {
        self.dispatch_message(false, cx)
    }
    fn dispatch_message(&mut self, retry: bool, cx: &mut Context<Self>) {
        if !retry
            && self
                .store
                .messages
                .current_topic()
                .is_some_and(|r| r.first().is_some())
        {
            self.show_toast(ToastKind::Info, t("请先完成第一条消息的发送"), cx);
            return;
        }
        if let Some(reason) = self.store.blocked_composer() {
            self.show_toast(ToastKind::Info, t(reason), cx);
            return;
        }
        if self.store.messages.selecting()
            || self.forward_source.is_some()
            || !self.transcripts.is_empty()
            || self.confirm_action.is_some()
        {
            return;
        }
        self.mention_picker = None;
        if !self.store.allow_mention_all() {
            self.store.messages.discard_all_mention();
        }
        let request = match self
            .store
            .messages
            .prepare_send_in(retry, self.desktop.language)
        {
            Ok(Some(request)) => request,
            Ok(None) => return,
            Err(e) => {
                self.show_toast(ToastKind::Error, e, cx);
                return;
            }
        };
        self.dispatch_prepared(request, cx);
    }

    fn retry_failed(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.store.messages.selecting()
            || self.forward_source.is_some()
            || !self.transcripts.is_empty()
            || self.confirm_action.is_some()
        {
            return;
        }
        if let Some(reason) = self.store.blocked_composer() {
            self.show_toast(ToastKind::Info, t(reason), cx);
            return;
        }
        match self.store.messages.prepare_resend(id) {
            Ok(request) => self.dispatch_prepared(request, cx),
            Err(reason) => self.show_toast(ToastKind::Info, t(reason), cx),
        }
    }

    fn dispatch_prepared(&mut self, request: store::SendRequest, cx: &mut Context<Self>) {
        let progress = request.progress().map(|(callback, rx)| {
            let weak = self.session_handle(cx);
            cx.spawn(async move |_, cx| {
                while let Ok(update) = rx.recv().await {
                    weak.update(cx, |app, cx| {
                        if app.store.messages.update_progress(update) {
                            cx.notify();
                        }
                    });
                }
            })
            .detach();
            callback
        });
        self.sync_composer(cx);
        self.run_request(
            cx,
            async move {
                let result = request.execute(progress).await;
                (request, result)
            },
            |app, (request, result), cx| {
                let editing = request.editing();
                let cancelled = request.cancelled() && result.is_err();
                let (sent, error) = match result {
                    Ok(message) => (Some(message), None),
                    Err(e) => (None, Some(e)),
                };
                if !app.store.messages.finish_send(request, sent) {
                    return;
                }
                app.sync_composer(cx);
                if cancelled {
                    app.show_toast(ToastKind::Info, t("已取消上传"), cx);
                } else if error.is_none() && !editing {
                    if app
                        .store
                        .messages
                        .current_topic()
                        .and_then(|row| row.first())
                        == Some(store::FirstState::AwaitingTopic)
                    {
                        app.load_topics(false, cx);
                    } else {
                        app.return_to_latest(cx);
                    }
                } else if let Some(error) = error {
                    let action = if editing {
                        t("编辑消息")
                    } else {
                        t("发送消息")
                    };
                    app.show_toast(
                        ToastKind::Error,
                        tr_format!("{action}失败：{error}", "{action} failed: {error}"),
                        cx,
                    );
                }
            },
        );
        cx.notify();
    }

    fn apply_conversation_action(
        &mut self,
        id: String,
        action: ConversationAction,
        cx: &mut Context<Self>,
    ) {
        let mode = self.store.conversations.mode();
        self.run_request(
            cx,
            async move {
                let result = action.execute(mode, &id).await;
                (id, result)
            },
            move |app, (id, result), cx| match result {
                Ok(()) => {
                    if app.store.complete_conversation_action(id, action) {
                        app.close_deleted_chat(cx);
                    }
                }
                Err(e) => app.show_toast(
                    ToastKind::Error,
                    tr_format!("会话操作失败：{e}", "Conversation operation failed: {e}"),
                    cx,
                ),
            },
        );
    }

    fn toggle_conversation_pin(&mut self, id: String, cx: &mut Context<Self>) {
        if let Some(row) = self.store.conversations.get(&id) {
            self.apply_conversation_action(id, ConversationAction::Pin(!row.pinned), cx);
        }
    }

    fn toggle_conversation_mute(&mut self, id: String, cx: &mut Context<Self>) {
        if let Some(row) = self.store.conversations.get(&id) {
            self.apply_conversation_action(id, ConversationAction::Mute(!row.muted), cx);
        }
    }

    fn mark_selected_conversation_read(&mut self, cx: &mut Context<Self>) {
        if self.store.messages.topic_mode() {
            self.read_topic(cx);
            return;
        }
        if let Some(id) = self.store.messages.selected() {
            self.mark_conversation_read(id.to_owned(), cx);
        }
    }
    fn mark_conversation_read(&mut self, id: String, cx: &mut Context<Self>) {
        self.apply_conversation_action(id, ConversationAction::Read, cx);
    }
    fn delete_conversation(&mut self, id: String, cx: &mut Context<Self>) {
        self.apply_conversation_action(id, ConversationAction::Delete, cx);
    }

    fn open_join_team_modal(&mut self, cx: &mut Context<Self>) {
        self.add_menu_open = false;
        self.join_team_modal_open = true;
        self.store.team_lookup.clear();
        self.join_team_id.clear();
        self.set_text_input_value("join-team-id-input", String::new(), cx);
        cx.notify();
    }

    fn close_join_team_modal(&mut self, cx: &mut Context<Self>) {
        self.join_team_modal_open = false;
        self.store.team_lookup.clear();
        self.join_team_id.clear();
        self.set_text_input_value("join-team-id-input", String::new(), cx);
        cx.notify();
    }

    fn joined_team(&self, id: &str) -> Option<&ContactRow> {
        self.store.directory.rows().iter().find(|r| {
            r.id == id
                && r.team
                    .as_ref()
                    .is_some_and(|t| t.is_valid_team && t.is_team_effective)
        })
    }
    fn join_team_quick(&mut self, cx: &mut Context<Self>) {
        let id = self.join_team_id.trim().to_owned();
        if id.is_empty() || self.store.team_lookup.busy() {
            return;
        }
        if self.store.team_lookup.result().is_none_or(|r| r.id != id) {
            let Some(revision) = self.store.team_lookup.search(&id, "") else {
                return;
            };
            if let Some(team) = self.joined_team(&id).and_then(|r| r.team.clone()) {
                self.store.team_lookup.found_team(revision, &id, Ok(team));
            } else {
                self.run_request(
                    cx,
                    async move {
                        let result = store::ContactLookup::find_team(&id).await;
                        (id, result)
                    },
                    move |app, (id, result), _| {
                        app.store.team_lookup.found_team(revision, &id, result)
                    },
                );
            }
            cx.notify();
            return;
        }
        if let Some(row) = self.joined_team(&id).cloned() {
            self.close_join_team_modal(cx);
            self.open_chat(
                row.conversation_id(self.store.account()),
                row.id,
                row.title,
                cx,
            );
            return;
        }
        if self
            .store
            .team_lookup
            .result()
            .and_then(|r| r.team.as_ref())
            .is_some_and(|t| t.join_mode == nim::TeamJoinMode::Private)
        {
            return;
        }
        let Some(revision) = self.store.team_lookup.begin_application() else {
            return;
        };
        self.run_request(cx, ContactStore::join_team(id), move |app, result, cx| {
            let active = app.store.team_lookup.finish(revision);
            match result {
                Ok(team) => {
                    let joined =
                        team.is_team_effective && team.is_valid_team && !team.team_id.is_empty();
                    if joined {
                        let contact = ContactRow::from_team(&team);
                        app.store
                            .conversations
                            .mark_joined(&contact.conversation_id(app.store.account()));
                        app.store.directory.upsert(contact);
                    }
                    app.load_contacts_after_login(cx);
                    if active {
                        // Keep the result visible while waiting for the
                        // TeamJoined event to switch the action to Go to chat.
                        app.show_toast(
                            ToastKind::Success,
                            if joined {
                                t("加入群组成功")
                            } else {
                                t("入群申请已发送")
                            },
                            cx,
                        );
                    }
                }
                Err(e) if active => app.show_toast(
                    ToastKind::Error,
                    if e.code == nim::ErrorCode::TeamInvitationLimit as u32 {
                        t("群组人数达到上限")
                    } else {
                        t("加入群组失败")
                    },
                    cx,
                ),
                Err(_) => {}
            }
        });
        cx.notify();
    }

    fn search_teams(&mut self, cx: &mut Context<Self>) {
        let keyword = self.contact_search.trim().to_owned();
        if keyword.is_empty() || self.contact_section != ContactSection::Groups {
            return;
        }
        self.run_request(
            cx,
            ContactStore::search_teams(keyword.clone()),
            move |app, result, cx| {
                if app.contact_search.trim() != keyword
                    || app.contact_section != ContactSection::Groups
                {
                    return;
                }
                match result {
                    Ok(teams) => {
                        for team in teams
                            .into_iter()
                            .filter(|t| t.is_valid_team && t.is_team_effective)
                        {
                            app.store.directory.upsert(ContactRow::from_team(&team));
                        }
                    }
                    Err(e) => app.show_toast(
                        ToastKind::Error,
                        tr_format!("搜索群组失败：{e}", "Team search failed: {e}"),
                        cx,
                    ),
                }
            },
        );
    }

    fn delete_selected_friend(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.store.directory.selected().map(str::to_owned) else {
            return;
        };
        self.request_confirm(ConfirmAction::DeleteFriend(id), cx)
    }
    fn delete_friend(&mut self, id: String, cx: &mut Context<Self>) {
        if self.store.directory.friend(&id).is_none() {
            return;
        }
        self.run_request(
            cx,
            async move {
                let result = ContactStore::delete_friend(&id).await;
                (id, result)
            },
            |app, (id, result), cx| match result {
                Ok(()) => {
                    app.store.directory.remove(&id, "好友");
                    if app.card.account == id {
                        app.dismiss_card(cx)
                    }
                    app.show_toast(ToastKind::Success, t("已删除好友"), cx);
                }
                Err(e) => app.show_toast(
                    ToastKind::Error,
                    tr_format!("删除好友失败：{e}", "Failed to delete friend: {e}"),
                    cx,
                ),
            },
        );
    }

    fn blacklist_selected_friend(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.store.directory.selected() else {
            return;
        };
        if self.store.directory.friend(id).is_some() {
            self.request_confirm(ConfirmAction::BlockFriend(id.to_owned(), true), cx);
        }
    }

    fn respond_to_request(&mut self, accept: bool, cx: &mut Context<Self>) {
        let directory = &self.store.directory;
        let me = self.store.account();
        let Some(request) = directory
            .friend_request(me)
            .map(ContactApplication::Friend)
            .or_else(|| directory.team_request(me).map(ContactApplication::Team))
        else {
            return;
        };
        let me = me.to_owned();
        let Some(id) = directory.selected().map(str::to_owned) else {
            return;
        };
        if !self.store.directory.start_response(id.clone()) {
            return;
        }
        let greeting = t("我已经同意了你的申请，现在开始聊天吧~");
        self.run_request(
            cx,
            async move {
                let result = request.respond(accept).await;
                let sent = if result.is_ok()
                    && accept
                    && let Some(chat) = request.greeting_target(&me)
                {
                    Some(ContactApplication::greet(&chat, greeting).await)
                } else {
                    None
                };
                (request, result, sent, me)
            },
            move |app, (request, result, sent, me), cx| {
                app.store.directory.finish_response(&id);
                match result {
                    Ok(()) => {
                        app.store.directory.resolve(request, accept, &me);
                        app.load_contacts_after_login(cx);
                        if let Some(sent) = sent {
                            match sent {
                                Ok(m) => {
                                    app.store.messages.apply_messages(vec![m]);
                                }
                                Err(e) => {
                                    app.show_toast(
                                        ToastKind::Error,
                                        tr_format!(
                                            "已同意，问候发送失败：{e}",
                                            "Accepted. Greeting failed: {e}"
                                        ),
                                        cx,
                                    );
                                    return;
                                }
                            }
                        }
                        app.show_toast(
                            ToastKind::Success,
                            if accept {
                                t("已同意")
                            } else {
                                t("已拒绝")
                            },
                            cx,
                        );
                    }
                    Err(e) => app.show_toast(
                        ToastKind::Error,
                        tr_format!("处理申请失败：{e}", "Request failed: {e}"),
                        cx,
                    ),
                }
            },
        );
    }

    fn conversation_action_button(
        &self,
        id: &'static str,
        label: String,
        cx: &Context<Self>,
        handler: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> impl IntoElement {
        ui::button(
            id,
            label,
            ui::ButtonVariant::Default,
            ui::ButtonSize::Small,
            false,
            false,
        )
        .text_size(px(12.0))
        .on_click(cx.listener(move |app, _, _, cx| handler(app, cx)))
    }

    fn menu_action_item(
        &self,
        id: &'static str,
        label: String,
        cx: &Context<Self>,
        handler: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> impl IntoElement {
        let asset = match id {
            "conversation-pin" => Some(if label == t("取消置顶") {
                "icon-cancel-top.png"
            } else {
                "icon-top.png"
            }),
            "conversation-mute" => Some(if label == t("取消免打扰") {
                "icon-cancel-mute.png"
            } else {
                "icon-mute.png"
            }),
            "conversation-read" => Some("read.png"),
            "conversation-groups" => Some("icon-team2.png"),
            "conversation-delete" | "msg-delete" | "topic-delete" => Some("icon-delete.png"),
            "msg-reply" => Some("icon-huifu.png"),
            "msg-forward" => Some("icon-zhuanfa.png"),
            "msg-reaction" => Some("quick-comment.png"),
            _ => None,
        };
        ui::components::menu_item(id, label.clone(), false)
            .h(px(32.))
            .text_size(px(14.))
            .when_some(asset, |v, file| {
                v.flex_row_reverse()
                    .justify_end()
                    .gap(px(8.))
                    .child(electron_img(file).size(px(13.)))
            })
            .action(id, label, true)
            .w_full()
            .on_click(cx.listener(move |app, _, window, cx| {
                app.chat_popup = None;
                handler(app, cx);
                if matches!(id, "msg-reply" | "msg-edit")
                    && !app.store.messages.composer_label().is_empty()
                {
                    window.focus(&app.text_inputs["message-composer"].read(cx).focus_handle());
                }
                cx.notify();
            }))
    }

    fn show_toast(&mut self, kind: ToastKind, text: impl Into<String>, cx: &mut Context<Self>) {
        let mut text = text.into();
        if matches!(kind, ToastKind::Error) && ui::i18n::english() {
            text = ui::i18n::diagnostic(&text);
        }
        self.status = text.clone();
        self.toast = Some(Toast {
            kind,
            text: text.clone(),
        });
        let weak = self.session_handle(cx);
        cx.spawn(async move |_, cx| {
            smol::Timer::after(Duration::from_secs(4)).await;
            weak.update(cx, |app, cx| {
                if app.toast.as_ref().is_some_and(|toast| toast.text == text) {
                    app.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn request_confirm(&mut self, action: ConfirmAction, cx: &mut Context<Self>) {
        self.confirm_action = Some(action);
        cx.notify();
    }

    fn cancel_confirm(&mut self, cx: &mut Context<Self>) {
        self.confirm_action = None;
        cx.notify();
    }

    fn confirm_action(&mut self, cx: &mut Context<Self>) {
        let Some(action) = self.confirm_action.take() else {
            return;
        };
        match action {
            ConfirmAction::DeleteFriend(id) => self.delete_friend(id, cx),
            ConfirmAction::BlockFriend(id, on) => {
                if self.store.directory.friend(&id).is_some()
                    && self.store.directory.block_list().contains(&id) != on
                {
                    self.change_block(id, on, cx);
                }
            }
            ConfirmAction::RemoveAiArchive(id) => self.keep_turns(&id, false, cx),
            ConfirmAction::DeleteCollection(id) => self.remove_collection(id, cx),
            ConfirmAction::DeleteSelection(selected) => self.delete_selection(selected, cx),
            ConfirmAction::DeleteConversation(id) => self.delete_conversation(id, cx),
            ConfirmAction::DeleteGroup(id) => self.delete_conversation_group(id, cx),
            ConfirmAction::ChangeTeam(id, action) => self.execute_team_action(id, action, cx),
            ConfirmAction::LeaveTeam(id) => {
                if self.store.directory.selected() == Some(id.as_str()) {
                    self.leave_selected_team(cx);
                }
            }
            ConfirmAction::Logout => self.logout(cx),
        }
        cx.notify();
    }

    fn confirm_copy(&self) -> (&'static str, &'static str) {
        match self.confirm_action {
            Some(ConfirmAction::DeleteFriend(_)) => (t("删除好友"), t("确认删除该好友？")),
            Some(ConfirmAction::BlockFriend(_, true)) => {
                (t("加入黑名单"), t("确认将该好友加入黑名单吗？"))
            }
            Some(ConfirmAction::BlockFriend(_, false)) => {
                (t("移出黑名单"), t("确认将该好友移出黑名单吗？"))
            }
            Some(ConfirmAction::RemoveAiArchive(_)) => (
                t("关闭本机记录"),
                t("将删除该数字人保存在本机的问答。当前登录期间仍可查看，确认关闭吗？"),
            ),
            Some(ConfirmAction::DeleteCollection(_)) => (t("删除收藏"), t("确定删除该收藏吗？")),
            Some(ConfirmAction::DeleteSelection(_)) => (t("删除"), t("是否确认删除选中的消息？")),
            Some(ConfirmAction::DeleteConversation(_)) => {
                (t("删除会话"), t("删除会话不会删除好友关系，确认继续吗？"))
            }
            Some(ConfirmAction::DeleteGroup(_)) => (
                t("删除分组"),
                t("分组删除后，其中的会话不会被删除，确认继续吗？"),
            ),
            Some(ConfirmAction::ChangeTeam(_, ref action)) => match action {
                TeamAction::Transfer(_) => (
                    t("转让群主"),
                    t("确认将群主转让给以下成员？转让后你将留在群内。"),
                ),
                TeamAction::Dismiss
                    if self
                        .store
                        .directory
                        .selected_team()
                        .is_some_and(|t| t.is_discussion) =>
                {
                    (
                        t("提醒"),
                        t("你是讨论组创建者，退出将解散讨论组，所有成员都将离开。确认继续吗？"),
                    )
                }
                TeamAction::Dismiss => (t("提醒"), t("是否确认解散该群聊？")),
                TeamAction::Kick(_) => (t("提醒"), t("是否确认移出该群成员？")),
                TeamAction::SetManager(_, true) => {
                    (t("设置管理员"), t("确认将以下成员设为管理员？"))
                }
                TeamAction::SetManager(_, false) => {
                    (t("取消管理员"), t("确认取消以下成员的管理员身份？"))
                }
                _ => (t("群管理"), t("确认更新群设置？")),
            },
            Some(ConfirmAction::LeaveTeam(_))
                if self
                    .store
                    .directory
                    .selected_team()
                    .is_some_and(|t| t.is_discussion) =>
            {
                (t("提醒"), t("是否确认退出该讨论组？"))
            }
            Some(ConfirmAction::LeaveTeam(_)) => (t("提醒"), t("是否确认退出该群聊？")),
            Some(ConfirmAction::Logout) => (t("退出登录"), t("你确认要退出登录？")),
            None => (t("确认操作"), t("确认继续吗？")),
        }
    }

    fn open_attachment(&mut self, message_id: String, cx: &mut Context<Self>) {
        let Some(message) = self
            .store
            .messages
            .rows()
            .iter()
            .find(|item| item.id == message_id)
        else {
            return;
        };
        let Some(attachment) = message.attachment.clone() else {
            self.show_toast(ToastKind::Info, t("该消息没有可预览的附件"), cx);
            return;
        };
        self.present_attachment(message_id.clone(), Some(message_id), attachment, cx);
    }

    fn save_preview(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.preview_message_id.clone() {
            self.download_attachment(id, cx);
        } else if let Some(item) = self.preview_attachment.clone() {
            self.save_transcript_file(item, cx);
        }
    }

    fn save_transcript_file(&mut self, item: AttachmentPreview, cx: &mut Context<Self>) {
        let name = playback::save_name(&item.name);
        let Some(path) = rfd::FileDialog::new().set_file_name(name).save_file() else {
            return;
        };
        self.show_toast(ToastKind::Info, t("正在下载附件…"), cx);
        self.run_request(
            cx,
            smol::unblock(move || {
                let dir = path.parent().ok_or(t("无效的保存路径"))?;
                let mut file =
                    tempfile::NamedTempFile::new_in(dir).map_err(|_| t("无法创建临时文件"))?;
                sdk::stream_nos(
                    &item.url,
                    256 * 1024 * 1024,
                    Duration::from_secs(120),
                    &mut file,
                    |_| true,
                )?;
                file.persist(&path).map_err(|_| t("无法保存附件"))?;
                Ok::<_, String>(())
            }),
            |app, result, cx| match result {
                Ok(()) => app.show_toast(ToastKind::Success, t("附件已保存"), cx),
                Err(e) => app.show_toast(ToastKind::Error, e, cx),
            },
        );
    }

    fn open_preview_resource(&mut self, cx: &mut Context<Self>) {
        let Some(attachment) = self.preview_attachment.clone() else {
            return;
        };
        let path = std::path::Path::new(
            attachment
                .path
                .strip_prefix("file://")
                .unwrap_or(&attachment.path),
        );
        if path.is_absolute() && path.is_file() {
            cx.open_with_system(path);
        } else if sdk::is_nos_url(&attachment.url) {
            cx.open_url(&attachment.url);
        } else {
            self.show_toast(ToastKind::Error, t("附件地址不可用，请重新下载"), cx);
        }
    }

    fn download_attachment(&mut self, message_id: String, cx: &mut Context<Self>) {
        let Some(message) = self
            .store
            .messages
            .rows()
            .iter()
            .find(|item| item.id == message_id)
            .cloned()
        else {
            return;
        };
        let Some(attachment) = message.source.attachment.clone() else {
            self.show_toast(ToastKind::Info, t("该消息没有可下载的附件"), cx);
            return;
        };
        let name = message
            .attachment
            .as_ref()
            .map(|item| item.name.clone())
            .filter(|item| !item.trim().is_empty())
            .unwrap_or_else(|| "nim-attachment".to_owned());
        let Some(save_path) = rfd::FileDialog::new()
            .set_file_name(playback::save_name(&name))
            .save_file()
        else {
            return;
        };
        let save_path = save_path.to_string_lossy().into_owned();
        self.show_toast(ToastKind::Info, t("正在下载附件…"), cx);
        self.run_request(
            cx,
            store::MessageStore::download(attachment, message_id, save_path),
            |app, result, cx| match result {
                Ok(path) => app.show_toast(
                    ToastKind::Success,
                    tr_format!("附件已下载到 {path}", "Downloaded to {path}"),
                    cx,
                ),
                Err(e) => app.show_toast(
                    ToastKind::Error,
                    tr_format!("下载附件失败：{e}", "Download failed: {e}"),
                    cx,
                ),
            },
        );
    }

    fn close_preview(&mut self, cx: &mut Context<Self>) {
        self.stop_playback();
        self.preview_attachment = None;
        self.preview_message_id = None;
        cx.notify();
    }

    fn handle_kicked_offline(&mut self, cx: &mut Context<Self>) {
        self.logout(cx);
        self.login_error = t("您已被踢下线，请重新登录").into();
        self.show_toast(ToastKind::Info, t("您已被踢下线"), cx);
    }
    fn logout(&mut self, cx: &mut Context<Self>) {
        self.stop_playback();
        self.ai_tasks.clear();
        self.subscriptions.take();
        #[cfg(target_os = "macos")]
        if self.store.notifications.enabled() {
            native::clear_notifications();
        }
        self.collection_scroll = Default::default();
        self.chat_settings = None;
        self.mention_picker = None;
        self.team_busy = false;
        self.store.reset();
        self.recall_timer_pending = false;
        self.robot = Default::default();
        self.dismiss_card(cx);
        self.topic = Default::default();
        self.set_text_input_value("topic-name", "", cx);
        self.set_text_input_value("topic-search", "", cx);
        self.set_text_input_value("robot-name", "", cx);
        if self.sdk_initialized {
            sdk::logout();
        }
        if !cfg!(test) {
            sdk::clear_saved_login(&sdk::data_dir());
        }
        self.auto_login_pending = false;
        self.sdk_initialized = false;
        self.page = Page::Login;
        self.close_ui = Default::default();
        self.about = None;
        self.status = t("已退出登录").to_owned();
        self.contact_section = ContactSection::None;
        self.reading_position = None;
        self.unread_below = false;
        self.jump_revision += 1;
        self.highlighted = None;
        self.jumped = false;
        self.message_search_open = false;
        self.conversation_group_dropdown_open = false;
        self.settings_menu_open = false;
        self.settings_modal_open = false;
        self.search_open = false;
        self.resize_origin = None;
        self.confirm_action = None;
        self.toast = None;
        self.message_search.clear();
        self.set_text_input_value("message-search-input", String::new(), cx);
        self.profile_open = false;
        self.profile_saving = false;
        self.fill_profile(Profile::default(), cx);
        self.friend_alias.clear();
        self.team_name.clear();
        self.team_intro.clear();
        self.team_announcement.clear();
        self.team_member_account.clear();
        self.team_selection.clear();
        self.initial_managers.clear();
        self.team_avatar = None;
        self.group_name.clear();
        self.group_controls_open = false;
        self.close_create_team_modal(cx);
        self.create_team_busy = false;
        self.close_add_friend_modal(cx);
        for key in self.text_inputs.keys().copied().collect::<Vec<_>>() {
            if !matches!(key, "login-account" | "login-app-key" | "login-mobile") {
                self.set_text_input_value(key, "", cx);
            }
        }
        self.set_token_visible(false, cx);
        self.set_text_input_value("ai-prompt", String::new(), cx);
        self.hovered_message = None;
        self.chat_popup = None;
        self.preview_attachment = None;
        self.preview_message_id = None;
        self.forward_busy = false;
        self.transcripts.clear();
        self.forward_source = None;
        self.forward_selected.clear();
        self.forward_search.clear();
        self.forward_comment.clear();
        self.set_text_input_value("forward-search-input", String::new(), cx);
        self.set_text_input_value("forward-comment-input", String::new(), cx);
        self.add_menu_open = false;
        self.add_friend_modal_open = false;
        self.add_friend_search.clear();
        self.set_text_input_value("add-friend-search-input", String::new(), cx);
        self.create_team_modal_open = false;
        self.create_team_name.clear();
        self.set_text_input_value("create-team-name-input", String::new(), cx);
        self.join_team_modal_open = false;
        self.store.team_lookup.clear();
        self.join_team_id.clear();
        self.set_text_input_value("join-team-id-input", String::new(), cx);
        cx.notify();
    }

    fn set_text_input_value(
        &mut self,
        id: &'static str,
        value: impl Into<String>,
        cx: &mut Context<Self>,
    ) {
        let value = value.into();
        if let Some(input) = self.text_inputs.get(id).cloned() {
            let current = input.update(cx, |input, cx| {
                input.set_value(value, cx);
                input.value().to_owned()
            });
            self.input_changed(id, current, cx);
        }
    }

    fn text_input_entity(
        &self,
        id: &'static str,
        cx: &Context<Self>,
    ) -> Option<(Entity<ui::text_input::RuneTextInput>, FocusHandle)> {
        let input = self.text_inputs.get(id)?.clone();
        let focus = input.read(cx).focus_handle();
        Some((input, focus))
    }

    fn set_token_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.show_token = visible;
        self.text_inputs["login-token"].update(cx, |input, cx| input.set_masked(!visible, cx));
    }

    fn login_input(&self, field: LoginField, cx: &Context<Self>) -> impl IntoElement {
        let clear_id = match field {
            LoginField::AppKey => "clear-login-app-key",
            LoginField::Account => "clear-login-account",
            LoginField::Token => "clear-login-token",
            LoginField::Mobile => "clear-login-mobile",
            LoginField::SmsCode => "clear-login-sms-code",
        };
        let input_id = match field {
            LoginField::AppKey => "login-app-key",
            LoginField::Account => "login-account",
            LoginField::Token => "login-token",
            LoginField::Mobile => "login-mobile",
            LoginField::SmsCode => "login-sms-code",
        };
        let (editor, editor_focus) = self
            .text_input_entity(input_id, cx)
            .unwrap_or_else(|| panic!("missing text input entity: {input_id}"));
        let editor_focus_for_mouse = editor_focus.clone();
        let mut field_view = ui::input_shell(input_id, &editor_focus, false)
            .text_size(px(14.0))
            .bg(rgb(PANEL))
            .border_color(rgb(0xdcdfe6))
            .rounded(px(4.0))
            .when(
                matches!(field, LoginField::Mobile | LoginField::SmsCode),
                |v| {
                    v.h(px(44.))
                        .px(px(5.))
                        .border_0()
                        .border_b_1()
                        .rounded_none()
                        .border_color(rgb(if self.invalid_login_field(field) {
                            0xf56c6c
                        } else {
                            0xdcdfe5
                        }))
                        .focus(|s| s.border_color(rgb(0x337eff)))
                },
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |_, _, window, _cx| {
                    window.focus(&editor_focus_for_mouse);
                }),
            );
        field_view =
            field_view.on_key_down(cx.listener(move |app, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "enter"
                    && !app.text_inputs[input_id].read(cx).is_composing()
                    && app.can_submit_login()
                {
                    match app.login_mode {
                        LoginMode::Token => app.login(cx),
                        LoginMode::Sms => app.login_by_sms_code(cx),
                    }
                    cx.stop_propagation();
                }
            }));
        let content = if field == LoginField::Mobile {
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().flex_shrink_0().text_color(rgb(TEXT)).child("+86"))
                .child(div().flex_shrink_0().h(px(20.0)).w(px(1.0)).bg(rgb(BORDER)))
                .child(editor)
                .into_any_element()
        } else {
            editor.into_any_element()
        };
        field_view = field_view.child(content);
        let has_value = !self.field_value(field).is_empty();
        field_view
            .when(has_value && !self.fixed_login_mode, |field_view| {
                field_view.child(
                    div()
                        .id(clear_id)
                        .action(clear_id, t("清空"), true)
                        .size(px(20.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(10.0))
                        .text_color(rgb(SUBTEXT))
                        .hover(|style| style.bg(rgb(BORDER)).text_color(rgb(TEXT)))
                        .cursor(CursorStyle::PointingHand)
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.clear_login_field(field, cx);
                        }))
                        .child(electron_img("icon-guanbi.png").size(px(12.0))),
                )
            })
            .when(field == LoginField::Token, |field_view| {
                field_view.child(
                    div()
                        .id("toggle-token-visibility")
                        .action(
                            "toggle-token-visibility",
                            if self.show_token {
                                t("隐藏")
                            } else {
                                t("显示")
                            },
                            true,
                        )
                        .size(px(28.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(4.0))
                        .text_color(rgb(SUBTEXT))
                        .hover(|style| style.bg(rgb(BORDER)).text_color(rgb(TEXT)))
                        .cursor(CursorStyle::PointingHand)
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.set_token_visible(!app.show_token, cx);
                            cx.notify();
                        }))
                        .child(
                            img(electron_image_source(if self.show_token {
                                "eye-off.png"
                            } else {
                                "eye.png"
                            }))
                            .size(px(18.0)),
                        ),
                )
            })
    }

    fn search_input(&self, cx: &Context<Self>) -> impl IntoElement {
        let (editor, focus) = self
            .text_input_entity("search-input", cx)
            .expect("search input entity is initialized");
        ui::input_shell("search-input", &focus, false)
            .h(px(40.0))
            .rounded(px(5.))
            .px(px(10.))
            .w_full()
            .text_size(px(14.0))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |_, _, window, _cx| {
                    window.focus(&focus);
                }),
            )
            .on_key_down(
                cx.listener(|app, event, window, cx| {
                    app.handle_search_submit_key(event, window, cx)
                }),
            )
            .child(electron_img("icon-sousuo.png").size(px(16.0)).opacity(0.58))
            .child(editor)
            .when(!self.search.is_empty(), |field| {
                field.child(
                    div()
                        .id("clear-search")
                        .action("clear-search", t("清空搜索"), true)
                        .size(px(20.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(10.0))
                        .text_color(rgb(SUBTEXT))
                        .hover(|style| style.bg(rgb(BORDER)).text_color(rgb(TEXT)))
                        .cursor(CursorStyle::PointingHand)
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.search.clear();
                            app.set_text_input_value("search-input", String::new(), cx);
                            app.store.messages.clear_search();
                            cx.notify();
                        }))
                        .child(electron_img("icon-guanbi.png").size(px(12.0))),
                )
            })
    }

    fn contact_search_input(&self, cx: &Context<Self>) -> impl IntoElement {
        let (editor, focus) = self
            .text_input_entity("contact-search-input", cx)
            .expect("contact search input entity is initialized");
        ui::input_shell("contact-search-input", &focus, false)
            .h(px(36.0))
            .w(px(250.0))
            .text_size(px(14.0))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |_, _, window, _cx| {
                    window.focus(&focus);
                }),
            )
            .on_key_down(cx.listener(|app, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "enter"
                    && !app.text_inputs["contact-search-input"]
                        .read(cx)
                        .is_composing()
                {
                    cx.stop_propagation();
                    app.search_teams(cx);
                }
            }))
            .child(editor)
            .when(!self.contact_search.is_empty(), |field| {
                field.child(
                    div()
                        .id("clear-contact-search")
                        .size(px(20.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(10.0))
                        .text_color(rgb(SUBTEXT))
                        .hover(|style| style.bg(rgb(BORDER)).text_color(rgb(TEXT)))
                        .cursor(CursorStyle::PointingHand)
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.contact_search.clear();
                            app.set_text_input_value("contact-search-input", String::new(), cx);
                            cx.notify();
                        }))
                        .child(electron_img("icon-guanbi.png").size(px(12.0))),
                )
            })
    }

    fn choose_attachment(&mut self, kind: &'static str, cx: &mut Context<Self>) {
        let title = match kind {
            "image" => t("选择图片"),
            "audio" => t("选择音频"),
            "video" => t("选择视频"),
            _ => t("选择文件"),
        };
        let mut dialog = rfd::FileDialog::new().set_title(title);
        dialog = match kind {
            "image" => dialog.add_filter(t("图片"), &["png", "jpg", "jpeg", "gif", "webp"]),
            "audio" => dialog.add_filter(t("音频"), &["aac", "amr", "wav", "mp3", "m4a"]),
            "video" => dialog.add_filter(t("视频"), &["mp4", "mov", "mkv", "webm"]),
            _ => dialog,
        };
        let Some(path) = dialog.pick_file() else {
            return;
        };
        self.stage_path(path, Some(kind), cx);
    }

    fn message_search_input(&self, cx: &Context<Self>) -> impl IntoElement {
        let (editor, focus) = self
            .text_input_entity("message-search-input", cx)
            .expect("message search input entity is initialized");
        ui::input_shell("message-search-input", &focus, false)
            .h(px(32.0))
            .pl(px(12.))
            .pr(px(0.))
            .bg(rgb(0xf8f8f8))
            .border_0()
            .text_size(px(14.))
            .rounded(px(8.))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |_, _, window, _cx| {
                    window.focus(&focus);
                }),
            )
            .on_key_down(cx.listener(|app, event, window, cx| {
                app.handle_message_search_submit_key(event, window, cx)
            }))
            .child(editor)
            .when(!self.message_search.is_empty(), |field| {
                field.child(
                    div()
                        .id("clear-message-search")
                        .action("clear-message-search", t("清空"), true)
                        .size(px(20.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(10.0))
                        .text_color(rgb(SUBTEXT))
                        .hover(|style| style.bg(rgb(BORDER)).text_color(rgb(TEXT)))
                        .cursor(CursorStyle::PointingHand)
                        .on_click(cx.listener(|app, _, _, cx| app.clear_message_search(cx)))
                        .child(electron_img("icon-guanbi.png").size(px(12.0))),
                )
            })
            .child(
                div()
                    .id("history-search")
                    .action("history-search", t("搜索"), true)
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(28.))
                    .ml(px(10.))
                    .px(px(8.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .text_color(rgb(PANEL))
                    .bg(rgb(0x4991dd))
                    .hover(|s| s.bg(rgb(0x2968b0)))
                    .active(|s| s.bg(rgb(0x1f5a96)))
                    .child(t("搜索"))
                    .on_click(cx.listener(|app, _, _, cx| app.search_messages(false, cx))),
            )
    }

    fn button_with_enabled(
        &self,
        id: &'static str,
        label: impl Into<String>,
        enabled: bool,
        cx: &Context<Self>,
        handler: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> impl IntoElement {
        let label = label.into();
        ui::button(
            id,
            label,
            ui::ButtonVariant::Primary,
            ui::ButtonSize::Large,
            !enabled,
            false,
        )
        .when(id == "login", |button| button.w_full())
        .on_click(cx.listener(move |app, _, _, cx| {
            if enabled {
                handler(app, cx);
            }
        }))
    }

    fn button(
        &self,
        id: &'static str,
        label: &'static str,
        cx: &Context<Self>,
        handler: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> impl IntoElement {
        self.button_with_enabled(id, label, true, cx, handler)
    }

    fn nav_item(
        &self,
        tab: MainTab,
        label: &'static str,
        asset_name: &'static str,
        selected_asset_name: &'static str,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let active = self.active_tab == tab;
        let dot = match tab {
            MainTab::Conversations => self
                .store
                .conversations
                .rows()
                .iter()
                .any(|r| r.unread > 0 && !r.muted),
            MainTab::Contacts => self.store.directory.unread_requests(self.store.account()) > 0,
            _ => false,
        };
        let id = match tab {
            MainTab::Conversations => "nav-conversations",
            MainTab::Collections => "nav-collections",
            MainTab::Contacts => "nav-contacts",
            MainTab::Me => "nav-me",
        };
        let asset = if active {
            selected_asset_name
        } else {
            asset_name
        };
        let icon_id = match tab {
            MainTab::Conversations => "nav-conversations-icon",
            MainTab::Collections => "nav-collections-icon",
            MainTab::Contacts => "nav-contacts-icon",
            MainTab::Me => "nav-me-icon",
        };
        div()
            .id(id)
            .action(id, label, true)
            .relative()
            .when(dot, |v| {
                v.child(
                    div()
                        .id("nav-dot")
                        .action(format!("{id}-dot"), t("未读"), false)
                        .absolute()
                        .top(px(2.))
                        .right(px(-4.))
                        .size(px(8.))
                        .border_1()
                        .border_color(rgb(PANEL))
                        .rounded_full()
                        .bg(rgb(DANGER)),
                )
            })
            .w(px(36.0))
            .h(px(45.0))
            .mb(px(25.0))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(0.0))
            .rounded(px(0.0))
            .bg(rgba(0x00000000))
            .cursor(CursorStyle::PointingHand)
            .hover(|style| style.bg(rgb(0xE4EEF8)))
            .on_click(cx.listener(move |app, _, _, cx| {
                if app.active_tab != tab {
                    app.stop_playback();
                    app.chat_popup = None;
                    if tab == MainTab::Collections && app.sdk_initialized {
                        app.collection_scroll = Default::default();
                        app.load_collections(false, cx);
                    }
                }
                app.active_tab = tab;
                app.hovered_message = None;
                app.page = match tab {
                    MainTab::Conversations => Page::Conversations,
                    MainTab::Collections => Page::Collections,
                    MainTab::Contacts => Page::Contacts,
                    MainTab::Me => Page::Me,
                };
                if tab == MainTab::Contacts {
                    app.contact_section = ContactSection::None;
                    app.store.directory.select(None);
                }
                cx.notify();
            }))
            .child(
                electron_img(asset)
                    .id(icon_id)
                    .size(px(24.0))
                    .when(!active, |icon| icon.opacity(0.5)),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(rgb(if active { BLUE } else { SUBTEXT }))
                    .child(label),
            )
    }

    fn render_shell(&self, cx: &Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(rgb(BG))
            .flex()
            .flex_col()
            .child(self.render_header(cx))
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .flex()
                    .child(self.render_sidebar(cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .min_h(px(0.0))
                            .flex()
                            .flex_col()
                            .child(self.render_safety_tip())
                            .child(div().flex_1().min_h(px(0.0)).child(match self.page {
                                Page::Conversations => {
                                    self.render_conversations(cx).into_any_element()
                                }
                                Page::Collections => self.render_collections(cx).into_any_element(),
                                Page::Contacts => self.render_contacts(cx).into_any_element(),
                                Page::Me => self.render_me(cx).into_any_element(),
                                Page::Login => self.render_contacts(cx).into_any_element(),
                            })),
                    ),
            )
    }

    fn render_safety_tip(&self) -> impl IntoElement {
        let (id, text, background, foreground) = match self.store.connection {
            nim::ConnectStatus::Connected => (
                "safety-tip",
                t(
                    "仅用于体验云信产品功能，请勿轻信汇款、中奖等涉及钱款的信息，勿拨打陌生电话，谨防受骗。",
                ),
                0xfff5e1,
                0xeb9718,
            ),
            nim::ConnectStatus::Disconnected => (
                "network-alert",
                t("当前网络不可用，请检查你当前网络设置。"),
                0xfee3e6,
                0xfc596a,
            ),
            _ => (
                "network-alert",
                t("当前IM连接已断开，正在重连..."),
                0xfee3e6,
                0xfc596a,
            ),
        };
        div()
            .id(id)
            .action(id, text, false)
            .h(px(36.))
            .flex_shrink_0()
            .w_full()
            .px(px(10.))
            .text_center()
            .truncate()
            .bg(rgb(background))
            .line_height(px(36.))
            .text_size(px(14.))
            .text_color(rgb(foreground))
            .child(text)
    }

    fn render_header(&self, cx: &Context<Self>) -> impl IntoElement {
        div()
            .h(px(60.0))
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(HEADER))
            .border_b_1()
            .border_color(rgb(0xD9D7D7))
            .child(
                div()
                    .w(px(600.0))
                    .max_w_full()
                    .px(px(16.))
                    .flex()
                    .items_center()
                    .child(self.search_trigger(cx))
                    .child(
                        div()
                            .id("header-add-button")
                            .action("header-add-button", t("添加"), true)
                            .ml(px(20.0))
                            .size(px(38.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.0))
                            .bg(rgb(PANEL))
                            .text_color(rgb(SUBTEXT))
                            .cursor(CursorStyle::PointingHand)
                            .hover(|style| style.bg(rgb(PANEL_MUTED)).text_color(rgb(TEXT)))
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.add_menu_open = !app.add_menu_open;
                                app.add_friend_modal_open = false;
                                app.create_team_modal_open = false;
                                app.join_team_modal_open = false;
                                cx.notify();
                            }))
                            .child(
                                electron_img("icon-tianjiaanniu.png")
                                    .id("header-add-icon")
                                    .size(px(16.0))
                                    .with_fallback(|| {
                                        div().size(px(16.0)).bg(rgb(0xFF0000)).into_any_element()
                                    }),
                            ),
                    ),
            )
    }

    fn render_sidebar(&self, cx: &Context<Self>) -> impl IntoElement {
        div()
            .w(px(60.0))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .bg(rgb(SIDEBAR))
            .border_r_1()
            .border_color(rgb(0xD9D7D7))
            .child(
                div()
                    .id("sidebar-profile")
                    .action("sidebar-profile", t("个人资料"), true)
                    .cursor_pointer()
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.stop_playback();
                        app.fill_profile(app.store.settings.profile().clone(), cx);
                        app.profile_open = true;
                        cx.notify();
                    }))
                    .mt(px(20.0))
                    .mb(px(20.0))
                    .size(px(36.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(18.0))
                    .child(self.user_avatar(self.store.account(), self.store.account(), 36.)),
            )
            .child(self.nav_item(
                MainTab::Conversations,
                t("会话"),
                "conversation.png",
                "conversation-selected.png",
                cx,
            ))
            .child(self.nav_item(
                MainTab::Collections,
                t("收藏"),
                "collection.png",
                "collection.png",
                cx,
            ))
            .child(self.nav_item(
                MainTab::Contacts,
                t("通讯录"),
                "contact.png",
                "contact-selected.png",
                cx,
            ))
            .child(div().flex_1())
            .child(
                div()
                    .id("sidebar-settings")
                    .action("sidebar-settings", t("设置"), true)
                    .size(px(36.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(5.0))
                    .cursor(CursorStyle::PointingHand)
                    .hover(|style| style.bg(rgb(0xE4EEF8)))
                    .mb(px(25.0))
                    .child(
                        electron_img("icon-zhankai.png")
                            .id("sidebar-settings-icon")
                            .size(px(22.0)),
                    )
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.settings_menu_open = !app.settings_menu_open;
                        app.settings_modal_open = false;
                        cx.notify();
                    })),
            )
    }

    fn render_conversations(&self, cx: &Context<Self>) -> impl IntoElement {
        let selected_group_label = self
            .store
            .conversations
            .selected_group()
            .and_then(|selected| {
                self.store
                    .conversations
                    .groups()
                    .iter()
                    .find(|group| group.group_id == selected)
            })
            .map(|group| group.name.clone())
            .unwrap_or_else(|| t("全部会话").to_owned());
        let group_menu = if self.conversation_group_dropdown_open {
            let menu = ui::components::menu("conversation-group-menu")
                .w_full()
                .child(
                    ui::components::menu_item_with_check(
                        "conversation-group-all",
                        t("全部会话"),
                        self.store.conversations.selected_group().is_none(),
                        false,
                    )
                    .w_full()
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.store.conversations.select_group(None);
                        app.conversation_group_dropdown_open = false;
                        cx.notify();
                    })),
                );
            self.store.conversations.groups().iter().enumerate().fold(
                menu,
                |menu, (index, group)| {
                    let group_id = group.group_id.clone();
                    let delete_id = group_id.clone();
                    let active =
                        self.store.conversations.selected_group() == Some(group_id.as_str());
                    let option = ui::components::menu_item_with_check(
                        ("conversation-group-option", index),
                        group.name.clone(),
                        active,
                        false,
                    )
                    .flex_1()
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.select_group(group_id.clone(), cx);
                        app.conversation_group_dropdown_open = false;
                        cx.notify();
                    }));
                    let delete = ui::components::inline_action(
                        ("delete-conversation-group", index),
                        t("删除"),
                        false,
                        true,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _, _, cx| {
                            cx.stop_propagation();
                        }),
                    )
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.request_confirm(ConfirmAction::DeleteGroup(delete_id.clone()), cx);
                    }));
                    menu.child(div().flex().items_center().child(option).child(delete))
                },
            )
        } else {
            ui::components::menu("conversation-group-menu").h(px(0.0))
        };
        let group_picker = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                ui::components::dropdown_trigger(
                    "conversation-group-trigger",
                    selected_group_label,
                    self.conversation_group_dropdown_open,
                    self.store.conversations.groups().is_empty(),
                )
                .w_full()
                .on_click(cx.listener(|app, _, _, cx| {
                    if !app.store.conversations.groups().is_empty() {
                        app.conversation_group_dropdown_open =
                            !app.conversation_group_dropdown_open;
                        cx.notify();
                    }
                })),
            )
            .when(self.conversation_group_dropdown_open, |picker| {
                picker.child(group_menu)
            });
        let conversation_controls = if !self.group_controls_open {
            div().h(px(0.0)).into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .p(px(10.))
                .child(
                    div()
                        .flex()
                        .gap(px(6.0))
                        .child(self.dialog_input("group-name", cx))
                        .child(self.conversation_action_button(
                            "create-conversation-group",
                            t("新建").to_owned(),
                            cx,
                            |app, cx| app.create_conversation_group(cx),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(SUBTEXT))
                                .child(t("会话分组")),
                        )
                        .child(group_picker),
                )
                .into_any_element()
        };
        let conversation_body = if self.store.conversations.rows().is_empty() {
            div()
                .id("conversation-list-empty")
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .child(
                    electron_img("empty.png")
                        .id("conversation-empty-image")
                        .size(px(125.0)),
                )
                .child(
                    div()
                        .mt(px(10.0))
                        .text_sm()
                        .text_color(rgb(0xA6ADB6))
                        .child(t("暂无会话")),
                )
                .into_any_element()
        } else {
            // No per-frame allocation or scan for the normal (ungrouped) inbox.
            let conversations = &self.store.conversations;
            let indices = conversations.group_indices();
            let count = indices
                .as_ref()
                .map_or(conversations.rows().len(), Vec::len);
            gpui::uniform_list(
                "conversation-list-scroll",
                count,
                cx.processor(move |app, range: std::ops::Range<usize>, _, cx| {
                    let rows = app.store.conversations.rows();
                    range
                        .filter_map(|index| {
                            let source = indices.as_ref().map_or(index, |visible| visible[index]);
                            Some(app.conversation_row(index, rows.get(source)?, cx))
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .into_any_element()
        };

        div()
            .size_full()
            .flex()
            .child(
                div()
                    .w(self.conversation_width)
                    .flex_shrink_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .bg(rgb(PANEL))
                    .child(conversation_controls)
                    .child(conversation_body),
            )
            .child(self.conversation_splitter(cx))
            .when(self.store.messages.topic_mode(), |v| {
                v.child(self.topic_column(cx))
            })
            .child(self.render_chat_panel(cx))
    }

    fn render_attachment_card(
        &self,
        message: &ChatMessage,
        index: usize,
        cx: &Context<Self>,
    ) -> AnyElement {
        let Some(attachment) = &message.attachment else {
            return div().into_any_element();
        };
        let enabled = !self.store.messages.selecting();
        let id = message.id.clone();
        let row = div()
            .id(("preview-attachment", index))
            .action(
                format!("preview-attachment-{index}"),
                t("预览附件"),
                enabled,
            )
            .when(enabled, |v| {
                v.cursor_pointer()
                    .hover(|v| v.opacity(0.8))
                    .on_click(cx.listener(move |app, _, _, cx| app.open_attachment(id.clone(), cx)))
            });
        if attachment.kind == "图片" {
            let width = if attachment.height == 0 || attachment.width == 0 {
                180.
            } else {
                (180. * attachment.width as f32 / attachment.height as f32).clamp(80., 540.)
            };
            return row
                .h(px(180.))
                .w(px(width))
                .max_w_full()
                .child(ui::media::Photo {
                    url: attachment.url.clone(),
                    local: attachment.path.clone(),
                    large: false,
                })
                .into_any_element();
        }
        if attachment.kind == "音频" {
            return row
                .child(self.audio_bubble(&message.id, attachment, message.is_self))
                .into_any_element();
        }
        if attachment.kind == "视频" {
            return row.child(self.video_bubble(attachment)).into_any_element();
        }
        row.child(ui::media::file_card(attachment, Some(message.is_self)))
            .into_any_element()
    }

    fn render_confirm_modal(&self, cx: &Context<Self>) -> AnyElement {
        let (title, body) = self.confirm_copy();
        let body = match &self.confirm_action {
            Some(ConfirmAction::DeleteFriend(id) | ConfirmAction::BlockFriend(id, _)) => format!(
                "{body}\n{}",
                self.store.directory.friend(id).map_or(id, |f| &f.title)
            ),
            Some(ConfirmAction::ChangeTeam(team, action)) => {
                let name = self
                    .store
                    .directory
                    .selected_team()
                    .filter(|t| &t.team_id == team)
                    .map_or(team.as_str(), |t| t.name.as_str());
                let target = match action {
                    TeamAction::Transfer(id)
                    | TeamAction::Kick(id)
                    | TeamAction::SetManager(id, _) => format!(" · {id}"),
                    _ => String::new(),
                };
                format!("{body}\n{name}（{team}）{target}")
            }
            _ => body.to_owned(),
        };
        ui::modal_backdrop("confirm-modal-overlay")
            .occlude()
            .on_click(cx.listener(|app, _, _, cx| app.cancel_confirm(cx)))
            .child(
                ui::components::popconfirm_panel("confirm-modal-panel")
                    .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
                    .w(px(380.0))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _, _, cx| {
                            cx.stop_propagation();
                        }),
                    )
                    .child(div().text_lg().text_color(rgb(TEXT)).child(title))
                    .child(div().text_sm().text_color(rgb(SUBTEXT)).child(body))
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(8.0))
                            .child(self.conversation_action_button(
                                "confirm-cancel",
                                t("取消").to_owned(),
                                cx,
                                |app, cx| app.cancel_confirm(cx),
                            ))
                            .child(self.button("confirm-ok", t("确定"), cx, |app, cx| {
                                app.confirm_action(cx)
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_preview_overlay(&self, cx: &Context<Self>) -> AnyElement {
        let Some(attachment) = self.preview_attachment.clone() else {
            return div().into_any_element();
        };
        #[cfg(target_os = "macos")]
        if attachment.kind == "视频" {
            return self.video_panel(cx);
        }
        if attachment.kind == "图片" {
            return self.photo_panel(&attachment, cx);
        }
        let is_audio = attachment.kind == "音频";
        let is_video = attachment.kind == "视频";
        let open_label = if is_audio {
            t("播放音频")
        } else if is_video {
            t("播放视频")
        } else {
            t("打开文件")
        };
        let detail = if ui::i18n::english() {
            attachment
                .detail()
                .replacen(&attachment.kind, t(&attachment.kind), 1)
                .replace('秒', "s")
        } else {
            attachment.detail()
        };
        let visual = if attachment.resource().is_some() {
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .child(
                    div()
                        .size(px(72.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(36.0))
                        .bg(rgb(0xEAF2FF))
                        .text_color(rgb(BLUE))
                        .text_xl()
                        .child(if is_audio {
                            "♫"
                        } else if is_video {
                            "▶"
                        } else {
                            "↧"
                        }),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(TEXT))
                        .child(attachment.name.clone()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(SUBTEXT))
                        .child(detail.clone()),
                )
                .into_any_element()
        } else {
            div()
                .text_color(rgb(SUBTEXT))
                .child(t("暂无可预览资源"))
                .into_any_element()
        };
        let has_resource = attachment.resource().is_some();
        let resource_action = (has_resource && self.preview_message_id.is_some()).then(|| {
            self.button(open_label, open_label, cx, |app, cx| {
                app.open_preview_resource(cx)
            })
        });
        let download_action = has_resource.then(|| {
            self.button("preview-download", t("下载"), cx, |app, cx| {
                app.save_preview(cx)
            })
        });
        div()
            .id("attachment-preview-overlay")
            .occlude()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000066))
            .on_click(cx.listener(|app, _, _, cx| app.close_preview(cx)))
            .child(
                div()
                    .id("attachment-preview-panel")
                    .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
                    .w(px(680.0))
                    .max_w(gpui::relative(0.96))
                    .h(px(540.0))
                    .max_h(gpui::relative(0.96))
                    .p(px(20.0))
                    .bg(rgb(PANEL))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .rounded(px(14.0))
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _, _, cx| {
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.0))
                                    .child(div().text_lg().text_color(rgb(TEXT)).child(
                                        if attachment.name.trim().is_empty() {
                                            tr_format!(
                                                "{}附件",
                                                "{} attachment",
                                                t(&attachment.kind)
                                            )
                                        } else {
                                            attachment.name.clone()
                                        },
                                    ))
                                    .child(div().text_xs().text_color(rgb(SUBTEXT)).child(detail)),
                            )
                            .child(self.conversation_action_button(
                                "close-preview",
                                t("关闭").to_owned(),
                                cx,
                                |app, cx| app.close_preview(cx),
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(rgb(PANEL_MUTED))
                            .rounded(px(10.0))
                            .child(visual),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(8.0))
                            .when_some(resource_action, |row, action| row.child(action))
                            .when_some(download_action, |row, action| row.child(action)),
                    ),
            )
            .into_any_element()
    }

    fn render_chat_panel(&self, cx: &Context<Self>) -> AnyElement {
        if self.store.messages.topic_index() {
            return self.topic_blank(cx);
        }
        if self.store.messages.selected().is_none() {
            return div()
                .flex_1()
                .h_full()
                .bg(rgb(PANEL))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(260.0))
                        .h(px(260.0))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .relative()
                        .top(px(-24.0))
                        .child(
                            electron_img("welcome-cloud.png")
                                .id("conversation-welcome-image")
                                .w(px(260.0)),
                        )
                        .child(
                            div()
                                .mt(px(6.0))
                                .text_color(rgb(0x666666))
                                .child(t("欢迎使用云信")),
                        ),
                )
                .into_any_element();
        }
        let title = self
            .store
            .messages
            .selected()
            .and_then(|id| {
                self.store
                    .conversations
                    .rows()
                    .iter()
                    .find(|item| item.id == id)
            })
            .map(|item| item.title.clone())
            .unwrap_or_else(|| t("选择一个会话").to_owned());
        let messages = self.chat_messages(cx);
        div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .min_w(px(0.))
            .bg(rgb(PANEL))
            .child(self.chat_header(title, cx))
            .when_some(
                self.store.stranger().filter(|_| !self.stranger_dismissed),
                |v, name| v.child(self.stranger_tip(name, cx)),
            )
            .when(self.store.messages.topic_mode(), |v| {
                v.child(self.topic_status(cx))
            })
            .child(messages)
            .child(if self.store.messages.selecting() {
                self.multi_toolbar(cx)
            } else if let Some(reason) = self.store.blocked_composer() {
                div()
                    .id("blocked-composer")
                    .action("blocked-composer", t(reason), false)
                    .h(px(98.))
                    .bg(rgb(PANEL))
                    .text_color(rgb(SUBTEXT))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(t(reason))
                    .into_any_element()
            } else {
                self.composer(cx)
            })
            .when(self.unread_below || self.jumped, |v| {
                v.child(self.return_to_latest_button(cx))
            })
            .into_any_element()
    }

    fn render_contacts(&self, cx: &Context<Self>) -> impl IntoElement {
        let section = self.contact_section;
        let selected = self.store.directory.selected().map(str::to_owned);
        let filtered = self.store.directory.filtered(section, &self.contact_search);
        let section_title = match section {
            ContactSection::None => None,
            ContactSection::Requests => Some(t("验证消息")),
            ContactSection::Blacklist => Some(t("黑名单")),
            ContactSection::Friends => Some(t("我的好友")),
            ContactSection::Groups => Some(t("群组")),
            ContactSection::Robots => Some(t("我的机器人")),
        };
        let empty_text = match section {
            ContactSection::Requests => t("暂无验证消息"),
            ContactSection::Blacklist => t("暂无黑名单"),
            ContactSection::Friends => t("暂无好友"),
            ContactSection::Groups => t("暂无群组"),
            ContactSection::Robots => t("暂无机器人"),
            ContactSection::None => "",
        };

        let no_contacts = filtered.is_empty();
        let detail = filtered
            .iter()
            .find(|c| selected.as_deref() == Some(&c.id))
            .cloned();
        let list = filtered.into_iter().enumerate().fold(
            div().id("contact-list").flex().flex_col().bg(rgb(PANEL)),
            |list, (index, item)| {
                let is_selected = selected.as_deref() == Some(item.id.as_str());
                let id = item.id.clone();
                list.child(
                    div()
                        .id(("contact-row", index))
                        .action(format!("contact-{index}"), item.title.clone(), true)
                        .h(px(60.0))
                        .px(px(20.0))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .border_b_1()
                        .border_color(rgb(0xF0F0F0))
                        .bg(rgb(if is_selected { 0xEAF2FF } else { PANEL }))
                        .hover(|style| style.bg(rgb(0xF8F9FA)))
                        .cursor(CursorStyle::PointingHand)
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.select_contact(id.clone(), cx);
                        }))
                        .child(avatar(
                            &item.id,
                            item.nickname.as_deref().unwrap_or(&item.title),
                            item.avatar.as_deref(),
                            if item.kind == "好友" { 42. } else { 36. },
                        ))
                        .child(if item.kind == "好友" {
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .flex()
                                .items_center()
                                .text_size(px(14.))
                                .line_height(px(19.6))
                                .text_color(rgb(0x333333))
                                .child(div().min_w(px(0.)).truncate().child(item.title.clone()))
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_color(rgb(0x999999))
                                        .child(t(self.store.presence.label(&item.id))),
                                )
                        } else {
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(14.))
                                        .text_color(rgb(TEXT))
                                        .child(item.title.clone()),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(12.))
                                        .text_color(rgb(SUBTEXT))
                                        .child(ui::i18n::contact_subtitle(&item)),
                                )
                        }),
                )
            },
        );

        let empty_state = div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(100.0))
            .text_sm()
            .text_color(rgb(0xA6ADB6))
            .child(
                electron_img("empty.png")
                    .id("message-empty-image")
                    .w(px(125.0))
                    .h(px(100.0)),
            )
            .child(empty_text);

        let detail_panel = if let Some(contact) = detail.as_ref().filter(|c| c.kind == "机器人")
        {
            self.bot_chat(contact, cx)
        } else if let Some(contact) = detail {
            let actions = match contact.kind.as_str() {
                "好友" => div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(self.dialog_input("friend-alias", cx))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(8.0))
                            .child(self.button("open-friend-chat", t("发消息"), cx, {
                                let account_id = contact.id.clone();
                                let title = contact.title.clone();
                                move |app, cx| {
                                    app.open_contact_chat(account_id.clone(), title.clone(), cx)
                                }
                            }))
                            .child(self.button(
                                "save-friend-alias",
                                t("保存备注"),
                                cx,
                                |app, cx| app.set_friend_alias(cx),
                            ))
                            .child(self.button(
                                "delete-friend",
                                t("删除好友"),
                                cx,
                                |app, cx| app.delete_selected_friend(cx),
                            ))
                            .child(self.button(
                                "blacklist-friend",
                                t("加入黑名单"),
                                cx,
                                |app, cx| app.blacklist_selected_friend(cx),
                            )),
                    )
                    .into_any_element(),
                "好友申请"
                    if self
                        .store
                        .directory
                        .friend_request(self.store.account())
                        .is_none() =>
                {
                    div()
                        .text_sm()
                        .text_color(rgb(SUBTEXT))
                        .child(t(contact.request_status.unwrap_or("等待对方验证")))
                        .into_any_element()
                }
                "好友申请" => div()
                    .flex()
                    .gap(px(8.0))
                    .child(self.button(
                        "accept-friend-request",
                        t("同意申请"),
                        cx,
                        |app, cx| app.respond_to_request(true, cx),
                    ))
                    .child(self.button(
                        "reject-friend-request",
                        t("拒绝申请"),
                        cx,
                        |app, cx| app.respond_to_request(false, cx),
                    ))
                    .into_any_element(),
                "群申请" | "群邀请"
                    if self
                        .store
                        .directory
                        .team_request(self.store.account())
                        .is_none() =>
                {
                    div()
                        .text_sm()
                        .child(t(contact.request_status.unwrap_or("等待对方验证")))
                        .into_any_element()
                }
                "群申请" | "群邀请" => div()
                    .flex()
                    .gap(px(8.0))
                    .child(
                        self.button("accept-team-request", t("同意"), cx, |app, cx| {
                            app.respond_to_request(true, cx)
                        }),
                    )
                    .child(
                        self.button("reject-team-request", t("拒绝"), cx, |app, cx| {
                            app.respond_to_request(false, cx)
                        }),
                    )
                    .into_any_element(),
                "群组" => self.team_details(&contact, cx),
                "黑名单" => self
                    .button_with_enabled("unblock-account", t("移出黑名单"), true, cx, {
                        let account_id = contact.id.clone();
                        move |app, cx| app.unblock_account(account_id.clone(), cx)
                    })
                    .into_any_element(),
                _ => div().into_any_element(),
            };
            div()
                .id("contact-detail-scroll")
                .overflow_y_scroll()
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .p(px(24.0))
                .bg(rgb(BG))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(avatar(
                    &contact.id,
                    contact.nickname.as_deref().unwrap_or(&contact.title),
                    contact.avatar.as_deref(),
                    72.,
                ))
                .child(
                    div()
                        .text_xl()
                        .text_color(rgb(TEXT))
                        .child(contact.title.clone()),
                )
                .child(div().text_sm().text_color(rgb(SUBTEXT)).child(format!(
                    "{} · {}",
                    t(&contact.kind),
                    contact.id
                )))
                .child(
                    div()
                        .mt(px(8.0))
                        .p(px(18.0))
                        .bg(rgb(PANEL))
                        .border_1()
                        .border_color(rgb(BORDER))
                        .rounded(px(10.0))
                        .text_color(rgb(TEXT))
                        .child(ui::i18n::contact_subtitle(&contact)),
                )
                .child(div().flex_shrink_0().child(actions))
                .into_any_element()
        } else {
            div().into_any_element()
        };

        let body = if section == ContactSection::None {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(260.0))
                        .h(px(260.0))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .relative()
                        .top(px(-24.0))
                        .child(
                            electron_img("welcome-cloud.png")
                                .id("contacts-welcome-image")
                                .w(px(260.0)),
                        )
                        .child(
                            div()
                                .mt(px(6.0))
                                .text_color(rgb(0x666666))
                                .child(t("欢迎使用云信")),
                        ),
                )
                .into_any_element()
        } else if self.store.directory.selected().is_some() {
            div()
                .size_full()
                .flex()
                .child(
                    div()
                        .w(px(330.0))
                        .h_full()
                        .bg(rgb(PANEL))
                        .border_r_1()
                        .border_color(rgb(BORDER))
                        .child(div().p(px(12.0)).child(self.contact_search_input(cx)))
                        .child(
                            div()
                                .id("contact-list-scroll")
                                .h_full()
                                .overflow_y_scroll()
                                .child(list),
                        ),
                )
                .child(detail_panel)
                .into_any_element()
        } else {
            div()
                .id("contact-page-list")
                .size_full()
                .bg(rgb(PANEL))
                .overflow_y_scroll()
                .when(section == ContactSection::Robots, |v| {
                    v.child(self.robot_list(cx))
                })
                .child(if section == ContactSection::Robots && no_contacts {
                    div().into_any_element()
                } else if no_contacts {
                    empty_state.into_any_element()
                } else if section == ContactSection::Robots {
                    div()
                        .child(
                            div()
                                .px(px(20.))
                                .py(px(10.))
                                .text_size(px(13.))
                                .text_color(rgb(SUBTEXT))
                                .child(t("AI 数字人")),
                        )
                        .child(list)
                        .into_any_element()
                } else {
                    list.into_any_element()
                })
                .into_any_element()
        };

        let menu_specs = [
            (
                ContactSection::Requests,
                "valid-msg",
                "icon-yanzheng.png",
                t("验证消息"),
            ),
            (
                ContactSection::Blacklist,
                "blacklist",
                "icon-lahei2.png",
                t("黑名单"),
            ),
            (
                ContactSection::Friends,
                "friends",
                "icon-friend.png",
                t("我的好友"),
            ),
            (
                ContactSection::Groups,
                "groups",
                "icon-team2.png",
                t("群组"),
            ),
            (ContactSection::Robots, "robots", "bot.png", t("我的机器人")),
        ];
        let menu = menu_specs.into_iter().fold(
            div().flex().flex_col().p(px(4.0)),
            |menu, (item_section, id, asset, label)| {
                let active = section == item_section;
                let icon_id = match item_section {
                    ContactSection::Requests => "contact-valid-msg-icon",
                    ContactSection::Blacklist => "contact-blacklist-icon",
                    ContactSection::Friends => "contact-friends-icon",
                    ContactSection::Groups => "contact-groups-icon",
                    ContactSection::Robots => "contact-robots-icon",
                    ContactSection::None => "contact-none-icon",
                };
                let count = if item_section == ContactSection::Requests {
                    self.store.directory.unread_requests(self.store.account())
                } else {
                    0
                };
                let menu_icon = match item_section {
                    ContactSection::Friends => div()
                        .size(px(36.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(18.0))
                        .bg(rgb(0x537FF4))
                        .child(electron_img(asset).id(icon_id).size(px(21.0)))
                        .into_any_element(),
                    ContactSection::Robots => div()
                        .size(px(36.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(18.0))
                        .bg(rgb(0xF5786A))
                        .child(electron_img(asset).id(icon_id).size(px(21.0)))
                        .into_any_element(),
                    _ => electron_img(asset)
                        .id(icon_id)
                        .size(px(36.0))
                        .into_any_element(),
                };
                menu.child(
                    div()
                        .id(id)
                        .action(id, label, true)
                        .h(px(60.0))
                        .mx(px(0.0))
                        .px(px(20.0))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .rounded(px(6.0))
                        .bg(rgb(if active { 0xE3F2FD } else { PANEL }))
                        .hover(|style| style.bg(rgb(0xF8F9FA)))
                        .cursor(CursorStyle::PointingHand)
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.select_contact_section(item_section, cx);
                        }))
                        .child(menu_icon)
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(14.0))
                                .text_color(rgb(if active { 0x1976D2 } else { TEXT }))
                                .child(label),
                        )
                        .when(count > 0, |item| {
                            item.child(
                                div()
                                    .id("verification-unread")
                                    .action("verification-unread", count.to_string(), false)
                                    .min_w(px(20.0))
                                    .h(px(20.0))
                                    .px(px(5.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(10.0))
                                    .bg(rgb(DANGER))
                                    .text_xs()
                                    .text_color(rgb(0xFFFFFF))
                                    .child(count.to_string()),
                            )
                        }),
                )
            },
        );

        div()
            .size_full()
            .flex()
            .bg(rgb(0xF5F5F5))
            .child(
                div()
                    .w(px(200.0))
                    .h_full()
                    .bg(rgb(PANEL))
                    .border_r_1()
                    .border_color(rgb(BORDER))
                    .child(menu),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .flex_col()
                    .when_some(section_title, |content, title| {
                        content.child(
                            div()
                                .h(px(67.0))
                                .px(px(20.0))
                                .flex()
                                .items_center()
                                .border_b_1()
                                .border_color(rgb(BORDER))
                                .text_size(px(16.0))
                                .text_color(rgb(0x333333))
                                .justify_between()
                                .child(title)
                                .when(section == ContactSection::Robots, |v| {
                                    v.child(
                                        div()
                                            .id("robot-create")
                                            .action("robot-create", t("创建机器人"), true)
                                            .cursor_pointer()
                                            .size(px(32.))
                                            .flex()
                                            .justify_center()
                                            .items_center()
                                            .rounded(px(6.))
                                            .hover(|s| s.bg(rgb(PANEL_MUTED)))
                                            .text_size(px(24.))
                                            .child("+")
                                            .on_click(
                                                cx.listener(|a, _, _, cx| a.open_robot(None, cx)),
                                            ),
                                    )
                                }),
                        )
                    })
                    .child(div().flex_1().min_h(px(0.0)).child(body)),
            )
    }

    fn render_me(&self, cx: &Context<Self>) -> impl IntoElement {
        let collection_list = self.store.collections.rows().iter().enumerate().fold(
            div().flex().flex_col().gap(px(8.0)),
            |list, (index, collection)| {
                let collection_id = collection.source.collection_id.clone();
                let text = collection.text.clone();
                list.child(
                    div()
                        .id(("collection-item", index))
                        .p(px(10.0))
                        .bg(rgb(PANEL_MUTED))
                        .rounded(px(8.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().flex_1().text_sm().text_color(rgb(TEXT)).child(text))
                        .child(self.conversation_action_button(
                            "remove-collection",
                            t("取消收藏").to_owned(),
                            cx,
                            move |app, cx| {
                                app.request_confirm(
                                    ConfirmAction::DeleteCollection(collection_id.clone()),
                                    cx,
                                )
                            },
                        )),
                )
            },
        );
        let block_list = self.store.directory.block_list().iter().enumerate().fold(
            div().flex().flex_col().gap(px(8.0)),
            |list, (index, account_id)| {
                let account_id_for_action = account_id.clone();
                list.child(
                    div()
                        .id(("blocked-account", index))
                        .h(px(38.0))
                        .px(px(10.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .bg(rgb(PANEL_MUTED))
                        .rounded(px(6.0))
                        .child(div().text_color(rgb(TEXT)).child(account_id.clone()))
                        .child(self.conversation_action_button(
                            "unblock-account",
                            t("移出黑名单").to_owned(),
                            cx,
                            move |app, cx| app.unblock_account(account_id_for_action.clone(), cx),
                        )),
                )
            },
        );
        div()
            .flex_1()
            .h_full()
            .p(px(32.0))
            .bg(rgb(BG))
            .child(div().text_xl().text_color(rgb(TEXT)).child(t("我的")))
            .child(div().pt(px(8.0)).text_color(rgb(SUBTEXT)).child(tr_format!(
                "当前账号：{}",
                "Account: {}",
                self.store.account()
            )))
            .child(
                div()
                    .pt(px(24.0))
                    .text_lg()
                    .text_color(rgb(TEXT))
                    .child(t("个人资料")),
            )
            .child(
                div()
                    .pt(px(10.0))
                    .flex()
                    .gap(px(8.0))
                    .child(self.dialog_input("profile-name", cx))
                    .child(self.dialog_input("profile-sign", cx))
                    .child(self.conversation_action_button(
                        "save-profile",
                        t("保存资料").to_owned(),
                        cx,
                        |app, cx| app.save_profile(cx),
                    )),
            )
            .child(
                div()
                    .pt(px(24.0))
                    .text_lg()
                    .text_color(rgb(TEXT))
                    .child(t("消息与隐私设置")),
            )
            .child(
                div()
                    .pt(px(12.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("toggle-mobile-push-row")
                            .h(px(42.0))
                            .px(px(12.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .rounded(px(8.0))
                            .hover(|style| style.bg(rgb(PANEL_MUTED)))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(TEXT))
                                    .child(t("桌面在线时手机推送")),
                            )
                            .child(
                                ui::components::switch(
                                    "toggle-mobile-push",
                                    self.store.settings.checked(Setting::MobilePush),
                                    !self.store.settings.available(Setting::MobilePush),
                                )
                                .on_click(cx.listener(
                                    |app, _, _, cx| app.toggle_setting(Setting::MobilePush, cx),
                                )),
                            ),
                    )
                    .child(
                        div()
                            .id("toggle-dnd-row")
                            .h(px(42.0))
                            .px(px(12.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .rounded(px(8.0))
                            .hover(|style| style.bg(rgb(PANEL_MUTED)))
                            .child(div().text_sm().text_color(rgb(TEXT)).child(t("免打扰")))
                            .child(
                                ui::components::switch(
                                    "toggle-dnd",
                                    self.store.settings.checked(Setting::DoNotDisturb),
                                    !self.store.settings.available(Setting::DoNotDisturb),
                                )
                                .on_click(cx.listener(
                                    |app, _, _, cx| app.toggle_setting(Setting::DoNotDisturb, cx),
                                )),
                            ),
                    ),
            )
            .child(
                div()
                    .pt(px(24.0))
                    .text_lg()
                    .text_color(rgb(TEXT))
                    .child(t("我的收藏")),
            )
            .child(div().pt(px(8.0)).text_sm().text_color(rgb(SUBTEXT)).child(
                if self.store.collections.rows().is_empty() {
                    t("暂无收藏消息").to_owned()
                } else {
                    tr_format!(
                        "共 {} 条收藏",
                        "Saved items: {}",
                        self.store.collections.total()
                    )
                },
            ))
            .child(div().pt(px(8.0)).child(collection_list))
            .child(
                div()
                    .pt(px(24.0))
                    .text_lg()
                    .text_color(rgb(TEXT))
                    .child(t("黑名单")),
            )
            .child(div().pt(px(8.0)).text_sm().text_color(rgb(SUBTEXT)).child(
                if self.store.directory.block_list().is_empty() {
                    t("暂无黑名单联系人").to_owned()
                } else {
                    tr_format!(
                        "共 {} 个联系人",
                        "Contacts: {}",
                        self.store.directory.block_list().len()
                    )
                },
            ))
            .child(div().pt(px(8.0)).child(block_list))
            .child(
                div()
                    .pt(px(28.0))
                    .text_xs()
                    .text_color(rgb(SUBTEXT))
                    .child("NIM IM UIKit · Rust + GPUI"),
            )
            .child(div().pt(px(18.0)).child(self.button(
                "logout-me",
                t("退出登录"),
                cx,
                |app, cx| app.request_confirm(ConfirmAction::Logout, cx),
            )))
    }
}

impl ImKitApp {
    fn dialog_input(&self, id: &'static str, cx: &Context<Self>) -> AnyElement {
        let (editor, focus) = self
            .text_input_entity(id, cx)
            .unwrap_or_else(|| panic!("missing dialog input entity: {id}"));
        let focus_for_mouse = focus.clone();
        ui::input_shell(id, &focus, false)
            .h(px(36.))
            .bg(rgb(0xF1F5F8))
            .rounded(px(5.))
            .when(id == "join-team-id-input", |field| {
                field
                    .bg(rgb(PANEL))
                    .border_color(rgb(0xd9d9d9))
                    .rounded(px(6.))
            })
            .when(
                matches!(id, "add-friend-search-input" | "create-team-search-input"),
                |field| {
                    field
                        .px(px(6.))
                        .child(electron_img("icon-sousuo.png").size(px(20.)).opacity(0.55))
                },
            )
            .on_key_down(cx.listener(move |app, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "enter" && !app.text_inputs[id].read(cx).is_composing() {
                    match id {
                        "add-friend-search-input" => app.search_add_friend(cx),
                        "join-team-id-input" => app.join_team_quick(cx),
                        "card-alias" => app.save_card_alias(cx),
                        "friend-alias" => app.set_friend_alias(cx),
                        "team-nick" => app.save_team_nick(cx),
                        "robot-name" => app.submit_robot(cx),
                        "topic-name" => app.confirm_topic(cx),
                        _ => return,
                    }
                    cx.stop_propagation();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |_, _, window, _cx| window.focus(&focus_for_mouse)),
            )
            .child(editor)
            .into_any_element()
    }

    fn render_add_menu(&self, cx: &Context<Self>) -> AnyElement {
        let item = |id: &'static str, asset: &'static str, label: &'static str| {
            div()
                .id(id)
                .action(id, label, true)
                .h(px(34.0))
                .px(px(10.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .rounded(px(6.0))
                .text_size(px(14.0))
                .text_color(rgb(TEXT))
                .cursor(CursorStyle::PointingHand)
                .hover(|style| style.bg(rgb(PANEL_MUTED)))
                .child(electron_img(asset).size(px(16.0)))
                .child(label)
        };
        div()
            .id("add-menu-overlay")
            .occlude()
            .size_full()
            .on_click(cx.listener(|app, _, _, cx| {
                app.add_menu_open = false;
                cx.notify();
            }))
            .child(
                div()
                    .id("add-menu-panel")
                    .absolute()
                    .left(gpui::relative(0.5))
                    .ml(px(275.))
                    .top(px(58.0))
                    .w(px(220.0))
                    .p(px(6.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .bg(rgb(PANEL))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .rounded(px(8.0))
                    .shadow_lg()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _, _, cx| cx.stop_propagation()),
                    )
                    .child(
                        item("add-menu-friend", "icon-tianjiahaoyou.png", t("添加好友"))
                            .on_click(cx.listener(|app, _, _, cx| app.open_add_friend_modal(cx))),
                    )
                    .child(
                        item("add-menu-team", "icon-chuangjianqunzu.png", t("创建群组"))
                            .on_click(cx.listener(|app, _, _, cx| app.open_create_team_modal(cx))),
                    )
                    .child(
                        item(
                            "add-menu-discussion",
                            "icon-chuangjianqunzu.png",
                            t("创建讨论组"),
                        )
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.open_create_team_modal(cx);
                            if app.create_team_modal_open {
                                app.create_discussion = true;
                                app.create_team_avatar = (uuid::Uuid::new_v4().as_u128()
                                    % contacts::TEAM_AVATARS.len() as u128)
                                    as usize;
                            }
                        })),
                    )
                    .child(
                        item("add-menu-join", "icon-join.png", t("加入群组"))
                            .on_click(cx.listener(|app, _, _, cx| app.open_join_team_modal(cx))),
                    ),
            )
            .into_any_element()
    }

    fn language_menu(&self, cx: &Context<Self>) -> AnyElement {
        let mut menu = ui::components::menu("language-options")
            .absolute()
            .left(px(156.))
            .top(px(4.))
            .occlude();
        for (id, label, language) in [
            ("language-zh", "简体中文", store::Language::Chinese),
            ("language-en", "English", store::Language::English),
        ] {
            menu = menu.child(
                ui::components::menu_item_with_check(
                    id,
                    label,
                    self.desktop.language == language,
                    false,
                )
                .action(id, label, true)
                .on_click(cx.listener(move |app, _, _, cx| {
                    cx.stop_propagation();
                    let prefs = store::DesktopPreferences {
                        language,
                        ..app.desktop
                    };
                    if !cfg!(test) && prefs.save(&sdk::data_dir()).is_err() {
                        app.show_toast(ToastKind::Error, t("设置保存失败"), cx);
                        return;
                    }
                    app.desktop = prefs;
                    ui::i18n::set(language);
                    #[cfg(all(target_os = "macos", not(test)))]
                    application_menu(cx);
                    app.language_open = false;
                    app.settings_menu_open = false;
                    app.update_chat_placeholder(cx);
                    cx.notify();
                })),
            );
        }
        menu.into_any_element()
    }

    fn render_settings_menu(&self, cx: &Context<Self>) -> AnyElement {
        let menu_item =
            |id: &'static str, asset: &'static str, label: &'static str, icon_size: f32| {
                let icon_id = match id {
                    "settings-language" => "settings-language-icon",
                    "settings-open" => "settings-open-icon",
                    "settings-logout" => "settings-logout-icon",
                    _ => "settings-menu-icon",
                };
                div()
                    .id(id)
                    .action(id, label, true)
                    .h(px(34.0))
                    .px(px(16.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .rounded(px(6.0))
                    .text_size(px(14.0))
                    .text_color(rgb(TEXT))
                    .cursor(CursorStyle::PointingHand)
                    .hover(|style| style.bg(rgb(PANEL_MUTED)))
                    .child(electron_img(asset).id(icon_id).size(px(icon_size)))
                    .child(label)
            };
        div()
            .id("settings-menu-overlay")
            .size_full()
            .occlude()
            .on_click(cx.listener(|app, _, _, cx| {
                app.settings_menu_open = false;
                cx.notify();
            }))
            .child(
                div()
                    .id("settings-menu-panel")
                    .absolute()
                    .left(px(54.0))
                    .bottom(px(54.0))
                    .w(px(160.0))
                    .p(px(6.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .bg(rgb(PANEL))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .rounded(px(8.0))
                    .shadow_lg()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _, _, cx| cx.stop_propagation()),
                    )
                    .child(
                        menu_item(
                            "settings-language",
                            "icon-zhongyingwen.png",
                            if ui::i18n::english() {
                                "English"
                            } else {
                                "简体中文"
                            },
                            16.0,
                        )
                        .child(div().flex_1())
                        .child(
                            electron_img("icon-jiantou.png")
                                .id("settings-language-arrow")
                                .size(px(12.0)),
                        )
                        .on_click(cx.listener(|app, _, _, cx| {
                            cx.stop_propagation();
                            app.language_open = !app.language_open;
                            cx.notify();
                        })),
                    )
                    .when(self.language_open, |panel| {
                        panel.child(self.language_menu(cx))
                    })
                    .child(
                        menu_item("settings-open", "icon-shezhi.png", t("设置"), 18.0).on_click(
                            cx.listener(|app, _, _, cx| {
                                app.settings_menu_open = false;
                                app.settings_modal_open = true;
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        menu_item(
                            "settings-logout",
                            "icon-tuichudenglu.png",
                            t("退出登录"),
                            16.0,
                        )
                        .text_color(rgb(DANGER))
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.settings_menu_open = false;
                            app.request_confirm(ConfirmAction::Logout, cx);
                        })),
                    ),
            )
            .into_any_element()
    }

    fn toggle_preference(&mut self, id: &str, cx: &mut Context<Self>) {
        let mut next = self.store.settings.preferences;
        if id == "setting-cloud-search" {
            next.cloud_search = !next.cloud_search;
        } else if id == "setting-cloud-conversation" {
            next.conversations = match next.conversations {
                sdk::ConversationMode::Local => sdk::ConversationMode::Cloud,
                sdk::ConversationMode::Cloud => sdk::ConversationMode::Local,
            };
        } else {
            next.team_managers = !next.team_managers;
        }
        if !cfg!(test)
            && next
                .save(&sdk::data_dir(), &self.app_key, self.store.account())
                .is_err()
        {
            self.show_toast(ToastKind::Error, t("设置保存失败"), cx);
            return;
        }
        self.store.update_preferences(next);
        cx.notify();
    }
    fn render_settings_modal(&self, cx: &Context<Self>) -> AnyElement {
        let mut options = div().rounded(px(8.)).bg(rgb(PANEL));
        for (id, label, setting, enabled) in [
            (
                "setting-cloud-conversation",
                t("是否开启云端会话"),
                None,
                false,
            ),
            (
                "setting-team-manager",
                t("是否开启群管理员功能"),
                None,
                true,
            ),
            ("setting-cloud-search", t("是否开启云端搜索"), None, false),
            ("setting-notification", t("桌面消息通知"), None, false),
            (
                "setting-mobile-push",
                t("桌面在线时手机推送"),
                Some(Setting::MobilePush),
                false,
            ),
            (
                "setting-dnd",
                t("免打扰"),
                Some(Setting::DoNotDisturb),
                false,
            ),
        ] {
            if id == "setting-notification" {
                options = options.child(
                    div()
                        .h(px(54.))
                        .px(px(10.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(div().text_size(px(16.)).child(t("关闭行为")))
                        .child(self.close_select(cx)),
                );
            }
            let search = id == "setting-cloud-search";
            let desktop = id == "setting-notification" && cfg!(target_os = "macos");
            let conversation = id == "setting-cloud-conversation";
            let managers = id == "setting-team-manager";
            let prefs = self.store.settings.preferences;
            let active = search
                || conversation
                || managers
                || (desktop && !self.store.notifications.pending())
                || setting.is_some_and(|key| self.store.settings.available(key));
            let checked = if conversation {
                prefs.conversations == sdk::ConversationMode::Cloud
            } else if managers {
                prefs.team_managers
            } else if desktop {
                self.store.notifications.enabled()
            } else if search {
                self.store.settings.cloud_search()
            } else {
                setting.map_or(enabled, |key| self.store.settings.checked(key))
            };
            let control = ui::components::switch(id, checked, !active)
                .action(id, label, active)
                .when(conversation || managers || search, |item| {
                    item.on_click(cx.listener(move |app, _, _, cx| app.toggle_preference(id, cx)))
                })
                .when(desktop && active, |item| {
                    item.on_click(
                        cx.listener(|app, _, _, cx| app.authorize_notifications(true, cx)),
                    )
                })
                .when_some(setting.filter(|_| active), |item, key| {
                    item.on_click(cx.listener(move |app, _, _, cx| app.toggle_setting(key, cx)))
                });
            options = options.child(
                div()
                    .h(px(if desktop { 60. } else { 42. }))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .text_size(px(16.))
                            .text_color(rgb(0))
                            .child(label)
                            .when(desktop, |v| {
                                v.child(
                                    div()
                                        .mt(px(4.))
                                        .text_size(px(12.))
                                        .text_color(rgb(0x999999))
                                        .child(t("收到新消息时显示系统通知")),
                                )
                            }),
                    )
                    .child(div().flex_1())
                    .when(conversation, |row| {
                        row.child(div().mr(px(12.)).text_xs().text_color(rgb(SUBTEXT)).child(
                            if self.store.conversations.mode() != prefs.conversations {
                                t("已更改，下次登录生效")
                            } else {
                                t("切换后下次登录生效")
                            },
                        ))
                    })
                    .when(!active, |row| {
                        row.child(div().mr(px(12.)).text_xs().text_color(rgb(SUBTEXT)).child(
                            if desktop {
                                t("正在确认通知权限")
                            } else if setting.is_some() {
                                t("正在同步或不可用")
                            } else if enabled {
                                t("按群权限开放")
                            } else {
                                t("暂未支持")
                            },
                        ))
                    })
                    .child(control),
            );
        }
        ui::modal_backdrop("settings-modal-overlay")
            .occlude()
            .items_start()
            .pt(px(100.))
            .on_click(cx.listener(|app, _, _, cx| {
                app.settings_modal_open = false;
                cx.notify();
            }))
            .child(
                ui::modal_panel()
                    .id("settings-modal-panel")
                    .border_0()
                    .action("settings-modal-panel", t("设置"), true)
                    .w(px(550.))
                    .h(px(500.))
                    .max_h_full()
                    .max_w_full()
                    .rounded(px(6.))
                    .p(px(0.))
                    .gap(px(0.))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _, _, cx| cx.stop_propagation()),
                    )
                    .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
                    .child(
                        div()
                            .h(px(58.))
                            .px(px(22.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_weight(gpui::FontWeight(500.))
                                    .text_color(rgb(TEXT))
                                    .child(t("设置")),
                            )
                            .child(
                                ui::components::icon_button_image(
                                    "close-settings-modal",
                                    electron_image_source("icon-guanbi.png"),
                                    16.,
                                    false,
                                )
                                .action("close-settings-modal", t("关闭设置"), true)
                                .rounded(px(4.))
                                .on_click(cx.listener(
                                    |app, _, _, cx| {
                                        app.settings_modal_open = false;
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .id("settings-body")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .px(px(20.))
                            .child(options),
                    )
                    .child(
                        div()
                            .h(px(70.))
                            .px(px(22.))
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(12.))
                            .child(
                                ui::button(
                                    "cancel-settings",
                                    t("取消"),
                                    ui::ButtonVariant::Default,
                                    ui::ButtonSize::Small,
                                    false,
                                    false,
                                )
                                .min_w(px(64.))
                                .rounded(px(4.))
                                .on_click(cx.listener(
                                    |app, _, _, cx| {
                                        app.settings_modal_open = false;
                                        cx.notify()
                                    },
                                )),
                            )
                            .child(
                                ui::button(
                                    "confirm-settings",
                                    t("确定"),
                                    ui::ButtonVariant::Primary,
                                    ui::ButtonSize::Small,
                                    false,
                                    false,
                                )
                                .min_w(px(64.))
                                .rounded(px(4.))
                                .on_click(cx.listener(
                                    |app, _, _, cx| {
                                        app.settings_modal_open = false;
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .when_some(self.close_ui.menu, |panel, active| {
                        panel.child(self.close_menu(active, cx))
                    }),
            )
            .into_any_element()
    }
}

impl ImKitApp {
    fn render_overlays(&self, cx: &Context<Self>) -> AnyElement {
        let toast = self.toast.as_ref().map(|toast| {
            ui::components::toast(
                "toast",
                toast.text.clone(),
                matches!(toast.kind, ToastKind::Error),
            )
            .absolute()
            .top(px(18.0))
            .right(px(24.0))
            .into_any_element()
        });
        let modal = if self.confirm_action.is_some() {
            self.render_confirm_modal(cx)
        } else if self.profile_open {
            self.profile_dialog(cx)
        } else if self.search_open {
            self.search_modal(cx)
        } else if self.card.visible() {
            self.user_card(cx)
        } else if self.topic.dialog.is_some() {
            self.render_topic_dialog(cx)
        } else if self.robot.open {
            self.render_robot(cx)
        } else if self.preview_attachment.is_some() {
            self.render_preview_overlay(cx)
        } else if let Some(transcript) = self.transcripts.last() {
            self.render_transcript(transcript, cx)
        } else if self.forward_source.is_some() {
            self.render_forward_modal(cx)
        } else if let Some(sheet) = self.chat_settings {
            self.settings_drawer(sheet, cx)
        } else if self.message_search_open {
            self.history_drawer(cx)
        } else if self.settings_modal_open {
            self.render_settings_modal(cx)
        } else if self.add_friend_modal_open {
            self.render_add_friend_modal(cx)
        } else if self.create_team_modal_open {
            self.render_create_team_modal(cx)
        } else if self.join_team_modal_open {
            self.render_join_team_modal(cx)
        } else {
            div().into_any_element()
        };
        div()
            .size_full()
            .absolute()
            .inset_0()
            .when(
                ui::targets::enabled()
                    && (self.profile_open
                        || self.search_open
                        || self.card.visible()
                        || self.topic.dialog.is_some()
                        || self.robot.open
                        || self.chat_popup.is_some()
                        || self.settings_menu_open
                        || self.settings_modal_open
                        || self.add_menu_open
                        || self.add_friend_modal_open
                        || self.create_team_modal_open
                        || self.join_team_modal_open
                        || self.confirm_action.is_some()
                        || !self.transcripts.is_empty()
                        || self.message_search_open
                        || self.chat_settings.is_some()
                        || self.forward_source.is_some()
                        || self.preview_attachment.is_some()),
                |view| view.child(ui::targets::start_layer()),
            )
            .when(
                self.settings_menu_open && !self.settings_modal_open,
                |view| view.child(self.render_settings_menu(cx)),
            )
            .when(
                self.add_menu_open
                    && !self.add_friend_modal_open
                    && !self.create_team_modal_open
                    && !self.join_team_modal_open,
                |view| view.child(self.render_add_menu(cx)),
            )
            .when(self.chat_popup.is_some(), |layer| {
                layer.child(self.render_chat_popup(cx))
            })
            .child(modal)
            .when_some(toast, |view, toast| view.child(toast))
            .into_any_element()
    }
}

impl Render for ImKitApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Reconcile remote recall, deletion and history clearing as well as local actions.
        if self.preview_message_id.as_deref().is_some_and(|id| {
            self.store
                .messages
                .get(id)
                .is_none_or(|m| m.recalled || m.attachment.is_none())
        }) {
            self.stop_playback();
            self.preview_attachment = None;
            self.preview_message_id = None;
        }
        if let Some((ChatPopup::Receipt(id), _)) = &self.chat_popup {
            if self.store.messages.receipt_detail(id).is_none() {
                self.chat_popup = None;
            }
        } else {
            self.store.messages.close_receipt_detail();
        }
        // Keep key events inside the visible GPUI layer when its editor is removed.
        if !self.login_observed && !self.fixed_login_mode {
            self.observe_login_fields(window, cx);
        }
        if !self.card_focus_observed {
            let focus = self.text_inputs["card-alias"].read(cx).focus_handle();
            cx.on_blur(&focus, window, |app, _, cx| app.save_card_alias(cx))
                .detach();
            self.card_focus_observed = true;
        }
        if !self.settings_menu_open {
            self.language_open = false;
        }
        if !self.settings_modal_open {
            self.close_ui.menu = None;
        }
        let layer = if self.confirm_action.is_some()
            || self.profile_open
            || self.settings_modal_open
            || self.settings_menu_open
        {
            ChatLayer::Dialog
        } else if self.create_team_modal_open && self.create_discussion {
            ChatLayer::Form("create-team-search-input")
        } else if self.search_open {
            ChatLayer::Form("search-input")
        } else if self.card.visible() {
            if self.store.directory.friend(&self.card.account).is_some() {
                ChatLayer::CardEditable
            } else {
                ChatLayer::Dialog
            }
        } else if self.robot.editing() {
            ChatLayer::Form("robot-name")
        } else if self.topic.dialog.as_ref().is_some_and(|d| !d.delete) {
            ChatLayer::Form("topic-name")
        } else if self.topic.dialog.is_some()
            || self.robot.open
            || !self.transcripts.is_empty()
            || self.preview_attachment.is_some()
            || self.forward_busy
        {
            ChatLayer::Dialog
        } else if self.forward_source.is_some() {
            ChatLayer::Forward
        } else if let Some(sheet) = self.chat_settings {
            ChatLayer::Settings(sheet)
        } else if self.message_search_open {
            ChatLayer::History
        } else if self.store.messages.selecting() && self.page == Page::Conversations {
            ChatLayer::Selecting
        } else {
            ChatLayer::Chat
        };
        if self.page != Page::Conversations
            || layer != ChatLayer::Chat
            || self.store.blocked_composer().is_some()
        {
            self.mention_picker = None;
            self.mention_composing = false;
        }
        if layer != self.chat_layer {
            let focus = match layer {
                ChatLayer::Form(id) => self.text_inputs[id].read(cx).focus_handle(),
                ChatLayer::Forward => self.text_inputs["forward-search-input"]
                    .read(cx)
                    .focus_handle(),
                ChatLayer::History => self.text_inputs["message-search-input"]
                    .read(cx)
                    .focus_handle(),
                _ => self.chat_focus.clone(),
            };
            if self.close_ui.prompt.is_none() && self.about.is_none() {
                window.focus(&focus);
            }
            self.chat_layer = layer;
        }
        self.auto_login_ready = true;
        let content = if self.page == Page::Login {
            self.render_login(cx)
        } else {
            self.render_shell(cx).into_any_element()
        };
        self.reading_position = None;
        let content_id = match self.page {
            Page::Login => "page-login",
            Page::Conversations => "page-conversations",
            Page::Collections => "page-collections",
            Page::Contacts => "page-contacts",
            Page::Me => "page-me",
        };
        div()
            .size_full()
            .track_focus(&self.chat_focus)
            .on_key_down(cx.listener(|app, event, window, cx| {
                app.handle_global_key(event, window, cx);
            }))
            .when(ui::targets::enabled(), |root| {
                root.child(ui::targets::start_layer())
            })
            .child(div().id(content_id).size_full().child(content))
            .child(self.render_overlays(cx))
            .when(self.about.is_some(), |v| v.child(self.about_panel(cx)))
            .when_some(self.close_ui.prompt.as_ref(), |root, prompt| {
                root.child(self.render_close_prompt(prompt, cx))
            })
            .when(self.resize_origin.is_some(), |root| {
                root.child(self.resize_overlay(cx))
            })
    }
}

impl Drop for ImKitApp {
    fn drop(&mut self) {
        self.stop_playback();
        self.ai_tasks.clear();
        self.subscriptions.take();
        if self.sdk_initialized {
            sdk::logout();
        }
    }
}

#[cfg(target_os = "macos")]
gpui::actions!(app, [QuitApp]);

#[cfg(target_os = "macos")]
fn application_menu(cx: &mut App) {
    use gpui::{Menu, MenuItem, OsAction};
    use ui::text_input as edit;
    cx.set_menus(vec![
        Menu {
            name: "NIM IM UIKit".into(),
            items: vec![
                MenuItem::action(t("关于"), about::ShowAbout),
                MenuItem::separator(),
                MenuItem::action(t("退出应用"), QuitApp),
            ],
        },
        Menu {
            name: t("编辑").into(),
            items: vec![
                MenuItem::os_action(t("撤销"), edit::Undo, OsAction::Undo),
                MenuItem::os_action(t("重做"), edit::Redo, OsAction::Redo),
                MenuItem::separator(),
                MenuItem::os_action(t("剪切"), edit::Cut, OsAction::Cut),
                MenuItem::os_action(t("复制"), edit::Copy, OsAction::Copy),
                MenuItem::os_action(t("粘贴"), edit::Paste, OsAction::Paste),
                MenuItem::os_action(t("全选"), edit::SelectAll, OsAction::SelectAll),
            ],
        },
    ]);
    // macOS appends its own Quit command to the Dock menu.
    cx.set_dock_menu(vec![
        MenuItem::action(t("显示窗口"), about::ShowWindow),
        MenuItem::separator(),
        MenuItem::action(t("关于"), about::ShowAbout),
    ]);
}

fn main() {
    Application::new().run(|cx: &mut App| {
        ui::text_input::bind_keys(cx);
        #[cfg(target_os = "macos")]
        {
            cx.on_action(|_: &QuitApp, cx| cx.quit());
            cx.bind_keys([gpui::KeyBinding::new("cmd-q", QuitApp, None)]);
        }
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1280.0), px(855.0)), cx);
        let force_activate = std::env::var("NIM_FORCE_ACTIVATE")
            .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        let window_handle = cx
            .open_window(
                WindowOptions {
                    focus: force_activate,
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    app_id: Some("com.netease.nim.im-kit-rune-ui".to_owned()),
                    ..Default::default()
                },
                |window, cx| {
                    window.set_window_title("NIM IM UIKit");
                    let window_handle = window.window_handle();
                    let view = cx.new(ImKitApp::new);
                    ImKitApp::observe_close(window, &view, cx);
                    view.update(cx, |app, cx| {
                        app.window_handle = Some(window_handle);
                        app.observe_notifications(window, cx);
                    });
                    view
                },
            )
            .unwrap();
        #[cfg(target_os = "macos")]
        {
            ImKitApp::bind_desktop_menu(window_handle.into(), cx);
            application_menu(cx);
        }
        if force_activate {
            let _ = window_handle.update(cx, |_, window, _| {
                window.activate_window();
                window.refresh();
            });
            cx.activate(true);
        }
    });
}
