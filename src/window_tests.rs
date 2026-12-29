//! GPUI virtual window with no OS input. Only ignored, opt-in tests use the SDK.
use super::*;
use gpui::{TestAppContext, VisualTestContext};
use model::ConversationRow;
use nim::Message;

fn target(key: &str) -> ui::targets::Target {
    let all = ui::targets::snapshot();
    all.iter()
        .find(|target| target.key == key)
        .cloned()
        .unwrap_or_else(|| {
            panic!(
                "missing {key} in {:?}",
                all.iter().map(|t| &t.key).collect::<Vec<_>>()
            )
        })
}
fn click(cx: &mut VisualTestContext, key: &str) {
    let t = target(key);
    assert!(t.enabled, "disabled {key}");
    cx.simulate_click(t.bounds.center(), Default::default());
    cx.run_until_parked();
}
fn shell(cx: &mut TestAppContext) -> (Entity<ImKitApp>, &mut VisualTestContext) {
    cx.update(ui::text_input::bind_keys);
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut app = ImKitApp::new(cx);
        app.page = Page::Conversations;
        app.store.login(sdk::LoginResult {
            account: "me".into(),
            ..Default::default()
        });
        for name in ["alice", "bob"] {
            app.store.directory.upsert(ContactRow {
                id: name.into(),
                title: name.into(),
                kind: "好友".into(),
                ..Default::default()
            });
            app.store.conversations.upsert(ConversationRow {
                id: p2p_conversation_id("me", name),
                title: name.into(),
                ..Default::default()
            });
        }
        app
    });
    cx.simulate_resize(size(px(1280.), px(840.)));
    cx.run_until_parked();
    (view, cx)
}

#[gpui::test]
fn create_team_picker_updates_without_polling(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "header-add-button");
    click(cx, "add-menu-team");
    assert!(!target("confirm-create-team").enabled);
    click(cx, "pick-member-0");
    click(cx, "pick-member-1");
    click(cx, "team-avatar-2");
    assert!(target("confirm-create-team").enabled);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.proposed_team_name(), "me、alice、bob");
        assert_eq!(app.create_team_avatar, 2);
    });
    click(cx, "remove-member-0");
    click(cx, "create-team-search-input");
    cx.simulate_input("bob");
    cx.update(|_, cx| assert_eq!(view.read(cx).create_team_search, "bob"));
    assert_eq!(target("pick-member-0").label, "bob");
    click(cx, "cancel-create-team");
    assert!(
        ui::targets::snapshot()
            .iter()
            .all(|t| t.key != "pick-member-0")
    );
    click(cx, "header-add-button");
    click(cx, "add-menu-friend");
    click(cx, "add-friend-search-input");
    cx.simulate_input("alice");
    assert!(target("search-add-friend").enabled);
    cx.simulate_keystrokes("cmd-a backspace");
    assert!(!target("search-add-friend").enabled);
}

#[gpui::test]
fn chat_drafts_survive_navigation(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    assert_eq!(
        ui::targets::snapshot()
            .iter()
            .filter(|t| t.key == "search-input")
            .count(),
        1
    );
    click(cx, "conversation-0");
    click(cx, "message-composer");
    cx.simulate_input("hello");
    assert!(target("send").enabled);
    click(cx, "conversation-1");
    assert!(!target("send").enabled);
    click(cx, "conversation-0");
    cx.update(|_, cx| assert_eq!(view.read(cx).store.messages.draft(), "hello"));
    click(cx, "nav-contacts");
    click(cx, "friends");
    click(cx, "contact-0");
    click(cx, "open-friend-chat");
    cx.update(|_, cx| assert_eq!(view.read(cx).page, Page::Conversations));
}

#[gpui::test]
fn login_fields_do_not_expose_secrets(cx: &mut TestAppContext) {
    cx.update(ui::text_input::bind_keys);
    let (view, cx) = cx.add_window_view(|_, cx| ImKitApp::new(cx));
    cx.run_until_parked();
    assert!(ui::targets::snapshot().iter().all(|target| !matches!(
        target.key.as_str(),
        "login-token" | "login-app-key" | "login-sms-code"
    )));
    click(cx, "login-account");
    cx.simulate_input("alice");
    cx.simulate_keystrokes("tab");
    cx.update(|window, cx| {
        assert!(
            view.read(cx).text_inputs["login-token"]
                .read(cx)
                .focus_handle()
                .is_focused(window)
        )
    });
    cx.simulate_keystrokes("shift-tab");
    cx.update(|window, cx| {
        assert!(
            view.read(cx).text_inputs["login-account"]
                .read(cx)
                .focus_handle()
                .is_focused(window)
        )
    });
}

#[gpui::test]
fn fixed_login_prefill_and_token_editing(cx: &mut TestAppContext) {
    cx.update(ui::text_input::bind_keys);
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut app = ImKitApp::new(cx);
        app.fixed_login_mode = true;
        app.login_mode = LoginMode::Token;
        app.set_text_input_value("login-app-key", "fixture-app", cx);
        app.set_text_input_value("login-account", "alice", cx);
        app.set_text_input_value("login-token", "fixture-token", cx);
        app
    });
    cx.simulate_resize(size(px(1000.), px(720.)));
    cx.run_until_parked();
    assert!(target("login").enabled);
    // The target canvas starts inside the one-pixel border.
    assert_eq!(
        target("fixed-login").bounds.dilate(px(1.)).size,
        size(px(520.), px(510.))
    );
    assert_eq!(target("login").bounds.size, size(px(360.), px(40.)));
    for masked in [false, true] {
        click(cx, "toggle-token-visibility");
        cx.update(|_, cx| {
            assert_eq!(
                view.read(cx).text_inputs["login-token"]
                    .read(cx)
                    .is_masked(),
                masked
            );
        });
        assert!(ui::targets::snapshot().iter().all(|t| {
            !matches!(t.key.as_str(), "login-token" | "login-app-key")
                && !t.label.contains("fixture-")
        }));
    }
    click(cx, "login-account");
    cx.simulate_keystrokes("tab cmd-a backspace");
    cx.run_until_parked();
    assert!(!target("login").enabled);
    assert_eq!(target("login-alert").label, "请补全：登录令牌");
    assert_eq!(
        target("login-account").bounds.dilate(px(1.)).size,
        size(px(360.), px(40.))
    );
    assert_eq!(target("login").bounds.size, size(px(360.), px(40.)));
    cx.simulate_input("replacement");
    cx.run_until_parked();
    assert!(target("login").enabled);
    assert!(
        ui::targets::snapshot()
            .iter()
            .all(|t| t.key != "login-alert")
    );
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            ui::i18n::set(store::Language::English);
            for id in ["login-app-key", "login-account", "login-token"] {
                app.set_text_input_value(id, "  ", cx);
            }
        })
    });
    cx.run_until_parked();
    assert_eq!(
        target("login-alert").label,
        "Complete: AppKey, Account, Token"
    );
    assert!(!target("login").enabled);
    ui::i18n::set(store::Language::Chinese);
}

#[gpui::test]
fn login_completion_restores_submitted_identity_and_clears_private_inputs(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| ImKitApp::new(cx));
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.set_text_input_value("login-app-key", " fixture-app ", cx);
            app.set_text_input_value("login-account", " alice ", cx);
            app.set_text_input_value("login-token", " fixture-token ", cx);
            let profile = app.submitted_profile();
            assert!(profile.token == "fixture-token");
            app.set_token_visible(true, cx);
            app.set_text_input_value("login-app-key", "another", cx);
            app.set_text_input_value("login-account", "bob", cx);
            app.set_text_input_value("login-token", "another", cx);
            app.set_text_input_value("login-sms-code", "0000", cx);
            app.accept_profile(profile, cx);
            assert!(app.app_key == "fixture-app");
            assert_eq!(app.account, "alice");
            assert!(app.token.is_empty() && app.sms_code.is_empty());
            assert!(app.text_inputs["login-token"].read(cx).is_masked());
            assert!(app.text_inputs["login-token"].read(cx).value().is_empty());
        })
    });
}

/// Runs GPUI's actual event dispatcher against the native test SDK. The virtual
/// window uses its own clipboard, focus and mouse and cannot activate macOS.
#[test]
#[ignore = "requires three private test profiles and an existing test group"]
fn native_window() {
    use std::{env, time::Instant};
    assert_eq!(env::var("NIM_NATIVE_TEST").as_deref(), Ok("1"));
    let ids: [String; 3] = env::var("NIM_TEST_ACCOUNTS")
        .unwrap()
        .split(',')
        .map(String::from)
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    let account = env::var("NIM_ACCOUNT").unwrap();
    assert!(
        ids.contains(&account)
            && env::var_os("NIM_DATA_DIR").is_some()
            && sdk::data_dir().ends_with(&account)
    );
    let profile =
        sdk::load_saved_login(&PathBuf::from(env::var_os("NIM_TEST_PROFILE_DIR").unwrap()))
            .unwrap();
    let group_name = format!("Rune 联调 {}", env::var("NIM_TEST_RUN").unwrap());
    let friend = if account == ids[0] { &ids[2] } else { &ids[0] };
    let mut cx = TestAppContext::single();
    cx.update(ui::text_input::bind_keys);
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut app = ImKitApp::new(cx);
        app.remember_login = false;
        app.fixed_login_mode = true;
        app.set_text_input_value("login-app-key", profile.app_key, cx);
        app.set_text_input_value("login-account", &account, cx);
        app.set_text_input_value("login-token", profile.token, cx);
        app
    });
    let wait = |cx: &mut VisualTestContext, stage: &str, ready: &dyn Fn(&ImKitApp) -> bool| {
        let start = Instant::now();
        loop {
            cx.run_until_parked();
            if cx.update(|_, cx| ready(view.read(cx))) {
                break;
            }
            if start.elapsed() >= Duration::from_secs(18) {
                sdk::logout();
                panic!("timeout at {stage}");
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        println!("PASS GPUI {stage}");
    };
    cx.simulate_resize(size(px(1280.), px(840.)));
    click(cx, "login");
    wait(cx, "login and contacts", &|app| {
        app.store.account() == account
            && app.store.directory.friend(friend).is_some()
            && app
                .store
                .directory
                .rows()
                .iter()
                .any(|c| c.title == group_name)
    });
    click(cx, "sidebar-profile");
    assert!(
        target("profile-avatar").enabled
            && target("profile-mobile").enabled
            && target("profile-email").enabled
    );
    click(cx, "profile-gender");
    click(cx, "gender-2");
    click(cx, "cancel-profile");
    let group_id = cx.update(|_, cx| {
        view.read(cx)
            .store
            .directory
            .rows()
            .iter()
            .find(|r| r.title == group_name)
            .unwrap()
            .id
            .clone()
    });
    click(cx, "header-add-button");
    click(cx, "add-menu-join");
    click(cx, "join-team-id-input");
    cx.simulate_input(&group_id);
    click(cx, "confirm-join-team");
    assert_eq!(target("confirm-join-team").label, "去聊天");
    click(cx, "close-contact-dialog");
    println!("PASS GPUI profile cancel and joined team search");
    if env::var("NIM_TEST_PRESENCE").as_deref() == Ok("1") {
        wait(cx, "presence subscription", &|app| {
            app.store.presence.subscribed(friend)
        });
    }
    click(cx, "header-add-button");
    click(cx, "add-menu-friend");
    click(cx, "add-friend-search-input");
    cx.simulate_input(friend);
    click(cx, "search-add-friend");
    wait(cx, "cloud search", &|app| {
        app.store
            .friend_lookup
            .result()
            .is_some_and(|r| r.id == *friend)
    });
    let direct = p2p_conversation_id(&account, friend);
    let receipt_run = env::var("NIM_TEST_RECEIPT_MARKER")
        .ok()
        .filter(|m| m.len() >= 6 && m.chars().all(|c| c.is_ascii_alphanumeric()));
    let sending = account == ids[0] && env::var("NIM_TEST_SEND_RECEIPT").as_deref() == Ok("1");
    let direct_marker = receipt_run
        .as_ref()
        .map(|m| format!("Rune 单聊自动回执 {m}"));
    let team_marker = receipt_run
        .as_ref()
        .map(|m| format!("Rune 群聊自动回执 {m}"));
    if account == ids[2]
        && let Some(text) = &direct_marker
    {
        cx.update(|_, cx| {
            view.update(cx, |app, _| {
                app.receipt_fixture = Some((direct.clone(), ids[0].clone(), text.clone()))
            })
        });
    }
    click(cx, "add-friend-chat");
    wait(cx, "direct history", &|app| {
        app.store.messages.selected() == Some(direct.as_str())
            && !app.store.messages.rows().is_empty()
    });
    if let Some(text) = &direct_marker {
        if sending {
            assert_eq!(friend, &ids[2]);
            if !cx.update(|_, cx| {
                view.read(cx)
                    .store
                    .messages
                    .rows()
                    .iter()
                    .any(|m| m.text == *text)
            }) {
                click(cx, "message-composer");
                cx.simulate_input(text);
                cx.update(|_, cx| assert_eq!(view.read(cx).store.messages.draft(), text));
                click(cx, "send");
            }
            wait(cx, "direct receipt fixture delivered", &|app| {
                app.store
                    .messages
                    .rows()
                    .iter()
                    .any(|m| m.text == *text && m.is_self && m.shows_receipt())
            });
        } else if account == ids[2] {
            wait(cx, "direct automatic read receipt", &|app| {
                app.store.messages.rows().iter().any(|m| {
                    m.text == *text
                        && m.source.sender_id == ids[0]
                        && m.source.message_status.read_receipt_sent
                })
            });
        } else if account == ids[0] && env::var("NIM_TEST_READ_COUNT").as_deref() == Ok("2") {
            wait(cx, "direct receipt in chat and conversation", &|app| {
                app.store.messages.rows().iter().any(|m| {
                    m.text == *text
                        && m.peer_read
                        && app.store.conversations.peer_read_time(&direct) >= m.timestamp
                })
            });
        }
    }
    click(cx, "chat-settings");
    click(cx, "chat-add-member");
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).create_team_selected.as_slice(),
            std::slice::from_ref(friend)
        )
    });
    click(cx, "cancel-create-team");
    println!("PASS GPUI direct settings and preselected friend");
    click(cx, "chat-header-avatar");
    wait(cx, "friend profile", &|app| {
        app.card.account == *friend && app.store.directory.profile(friend).is_some()
    });
    assert_eq!(target("card-action").label, "发消息");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    click(cx, "message-composer");
    cx.simulate_input("draft");
    click(cx, "nav-contacts");
    click(cx, "groups");
    let key = ui::targets::snapshot()
        .into_iter()
        .find(|t| t.key.starts_with("contact-") && t.label == group_name)
        .unwrap()
        .key;
    click(cx, &key);
    wait(cx, "three members", &|app| {
        app.store.directory.members().len() == 3
            && app
                .store
                .directory
                .members()
                .iter()
                .all(|m| ids.contains(&m.account_id))
    });
    if let Some(text) = &team_marker {
        assert_eq!(env::var("NIM_TEST_GROUP").as_deref(), Ok(group_id.as_str()));
        if account != ids[0] {
            cx.update(|_, cx| {
                view.update(cx, |app, _| {
                    app.receipt_fixture = Some((
                        model::team_conversation_id(&account, &group_id),
                        ids[0].clone(),
                        text.clone(),
                    ))
                })
            });
        }
    }
    click(cx, "open-team-chat");
    wait(cx, "group history", &|app| {
        app.store
            .messages
            .rows()
            .iter()
            .any(|m| m.text.contains("群聊同步验收"))
    });
    assert!(!target("send").enabled);
    wait(cx, "mention roster", &|app| {
        app.store.messages.roster().len() == 3
    });
    if account == ids[0] && env::var("NIM_TEST_PASTE_RECALL").as_deref() == Ok("1") {
        assert_eq!(env::var("NIM_TEST_GROUP").as_deref(), Ok(group_id.as_str()));
        let expected = model::team_conversation_id(&account, &group_id);
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(80, 48)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let image = Image::from_bytes(ImageFormat::Png, png.into_inner());
        let previous = cx.update(|_, cx| {
            let app = view.read(cx);
            assert_eq!(app.store.messages.selected(), Some(expected.as_str()));
            assert_eq!(app.store.directory.selected(), Some(group_id.as_str()));
            assert!(ids.iter().all(|id| {
                app.store
                    .messages
                    .roster()
                    .iter()
                    .any(|m| m.team_id == group_id && m.account_id == *id)
            }));
            app.store
                .messages
                .rows()
                .iter()
                .map(|m| m.id.clone())
                .collect::<std::collections::HashSet<_>>()
        });
        // This is the TestAppContext in-memory clipboard, never the OS pasteboard.
        click(cx, "message-composer");
        cx.simulate_input("未发送的草稿");
        cx.update(|_, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_image(&image)));
        cx.simulate_keystrokes("cmd-v");
        let photo = |m: &ChatMessage| {
            m.is_self
                && m.source.conversation_id == expected
                && m.shows_receipt()
                && !previous.contains(&m.id)
                && m.attachment.as_ref().is_some_and(|a| {
                    a.kind == "图片"
                        && a.name.starts_with("clipboard-")
                        && a.width == 80
                        && a.height == 48
                })
        };
        wait(cx, "paste sends only image", &|app| {
            app.store.messages.rows().iter().any(photo)
                && app.store.messages.upload_percent().is_none()
        });
        let (index, id) = cx.update(|_, cx| {
            let messages = &view.read(cx).store.messages;
            assert_eq!(messages.draft(), "未发送的草稿");
            let rows = messages.rows();
            let i = rows.iter().position(photo).unwrap();
            (i, rows[i].id.clone())
        });
        right_click(cx, &format!("bubble-{index}"));
        cx.update(|_, cx| {
            assert!(
                matches!(&view.read(cx).chat_popup,Some((chat::ChatPopup::Message(key),_)) if key==&id)
            )
        });
        click(cx, "msg-revoke");
        wait(cx, "pasted image recalled", &|app| {
            app.store
                .messages
                .get(&id)
                .is_some_and(|m| m.recalled && m.attachment.is_none())
                && !app.store.messages.can_reedit(&id)
        });
        click(cx, "message-composer");
        cx.simulate_keystrokes("cmd-a backspace");
    }
    if let Some(text) = &team_marker {
        if sending {
            let expected = model::team_conversation_id(&account, &group_id);
            cx.update(|_, cx| {
                assert_eq!(
                    view.read(cx).store.messages.selected(),
                    Some(expected.as_str())
                )
            });
            if !cx.update(|_, cx| {
                view.read(cx)
                    .store
                    .messages
                    .rows()
                    .iter()
                    .any(|m| m.text == *text)
            }) {
                click(cx, "message-composer");
                cx.simulate_input(text);
                cx.update(|_, cx| assert_eq!(view.read(cx).store.messages.draft(), text));
                click(cx, "send");
            }
            wait(cx, "team receipt fixture delivered", &|app| {
                app.store.messages.rows().iter().any(|m| {
                    m.text == *text
                        && m.is_self
                        && m.shows_receipt()
                        && m.source.message_config.read_receipt_enabled
                })
            });
        } else if account != ids[0] {
            wait(cx, "team automatic read receipt", &|app| {
                app.store.messages.rows().iter().any(|m| {
                    m.text == *text
                        && m.source.sender_id == ids[0]
                        && m.source.message_status.read_receipt_sent
                })
            });
        }
    }
    if account == ids[0]
        && let Ok(count) = env::var("NIM_TEST_READ_COUNT")
    {
        let count = count.parse::<u32>().unwrap();
        assert!((1..=2).contains(&count));
        let marker = team_marker.unwrap_or_else(|| {
            format!("群消息已读回执验收 · {}", env::var("NIM_TEST_RUN").unwrap())
        });
        wait(cx, "team read count", &|app| {
            app.store.messages.rows().iter().any(|m| {
                m.is_self
                    && m.text == marker
                    && m.team_receipt
                        .as_ref()
                        .is_some_and(|r| r.read_count == count && r.unread_count == 2 - count)
            })
        });
        let (index, id) = cx.update(|_, cx| {
            let rows = view.read(cx).store.messages.rows();
            let index = rows
                .iter()
                .position(|m| m.is_self && m.text == marker)
                .unwrap();
            (index, rows[index].id.clone())
        });
        if count == 2 {
            assert!(!target(&format!("message-receipt-{index}")).enabled);
        } else {
            click(cx, &format!("message-receipt-{index}"));
            wait(
                cx,
                "team read members",
                &|app| matches!(app.store.messages.receipt_detail(&id),Some(store::ReceiptState::Loaded(d)) if d.read_receipt.read_count==count && d.read_account_list.contains(&ids[1]) && d.unread_account_list.contains(&ids[2])==(count==1)),
            );
            if count == 1 {
                assert!(target("receipt-read-0").enabled && target("receipt-unread-0").enabled);
                click(cx, "receipt-read-0");
                wait(cx, "read member card", &|app| {
                    app.card.account == ids[1] && app.store.directory.profile(&ids[1]).is_some()
                });
            }
            cx.simulate_keystrokes("escape");
            cx.run_until_parked();
        }
    }
    click(cx, "message-composer");
    cx.simulate_input("@");
    cx.simulate_input(friend);
    click(cx, "mention-0");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.store.messages.draft().starts_with('@') && app.mention_picker.is_none());
    });
    cx.simulate_keystrokes("backspace");
    assert!(!target("send").enabled);
    println!("PASS GPUI mention inserted and cleared without sending");
    click(cx, "chat-settings");
    wait(cx, "settings members", &|app| {
        app.store.directory.members().len() == 3
    });
    assert!(target("team-nick").enabled && target("settings-mute").enabled);
    if account == ids[0] {
        click(cx, "team-management");
        assert!(target("team-consent").enabled && target("team-approval").enabled);
        click(cx, "team-allow-top");
        assert!(target("permission-manager").enabled);
        click(cx, "team-allow-top");
        click(cx, "settings-back");
        click(cx, "team-transfer");
        assert!(!target("picker-confirm").enabled);
        click(cx, "member-action-1");
        assert!(target("picker-confirm").enabled);
        click(cx, "picker-cancel");
        println!("PASS GPUI team permissions and transfer cancel");
    }
    click(cx, "team-info");
    click(cx, "settings-back");
    click(cx, "team-members-page");
    click(cx, "team-member-account");
    cx.simulate_input(friend);
    click(cx, "settings-back");
    click(cx, "settings-drawer-close");
    println!("PASS GPUI team drawer and member lookup");
    click(cx, "chat-history");
    cx.simulate_input("群聊同步验收");
    if account == ids[0] {
        cx.simulate_keystrokes("enter");
    } else {
        click(cx, "history-search");
    }
    wait(cx, "local history query", &|app| {
        assert_eq!(app.message_search, "群聊同步验收");
        if app.store.messages.search_results().is_empty() {
            let status = app.store.messages.search_status().unwrap_or("未提交");
            assert!(status == "正在搜索…", "history query status: {status}");
            false
        } else {
            true
        }
    });
    let hit = cx.update(|_, cx| {
        let app = view.read(cx);
        let message = &app.store.messages.search_results()[0];
        assert_eq!(
            app.store.messages.selected(),
            Some(message.source.conversation_id.as_str())
        );
        assert!(message.text.contains("群聊同步验收"));
        message.id.clone()
    });
    click(cx, "history-result-0");
    wait(cx, "local history jump", &|app| {
        app.highlighted.as_ref() == Some(&hit) && !app.message_search_open
    });
    if env::var("NIM_TEST_CLOUD_SEARCH").as_deref() == Ok("1") {
        let toggle = |cx: &mut VisualTestContext| {
            click(cx, "sidebar-settings");
            click(cx, "settings-open");
            click(cx, "setting-cloud-search");
            click(cx, "confirm-settings");
        };
        toggle(cx);
        cx.update(|_, cx| assert!(view.read(cx).store.settings.cloud_search()));
        click(cx, "chat-history");
        cx.simulate_input("群聊同步验收");
        click(cx, "history-search");
        wait(cx, "cloud history query", &|app| {
            if let Some(status) = app.store.messages.search_status() {
                assert_eq!(status, "正在搜索…", "history query status: {status}");
            }
            app.store
                .messages
                .search_results()
                .iter()
                .any(|r| r.id == hit)
        });
        click(cx, "history-result-0");
        toggle(cx);
        cx.update(|_, cx| assert!(!view.read(cx).store.settings.cloud_search()));
    }
    // Never forward arbitrary history. Only the two known, synthetic owner messages
    // in the opt-in three-person group may be included.
    if let Ok(group_id) = env::var("NIM_TEST_MERGE_GROUP") {
        let expected = model::team_conversation_id(&account, &group_id);
        let run = env::var("NIM_TEST_RUN").unwrap();
        let samples = [
            format!("群聊同步验收 · {run}"),
            format!("Rune 窗口发送验收 · {run}"),
        ];
        let card_index = |app: &ImKitApp| {
            app.store.messages.rows().iter().position(|r| {
                r.source.sender_id == ids[0]
                    && store::MergeCard::from_message(&r.source).is_some_and(|c| {
                        c.session_id == group_id
                            && c.abstracts.iter().map(|a| &a.content).eq(samples.iter())
                    })
            })
        };
        let verify = |app: &ImKitApp| {
            assert_eq!(app.store.messages.selected(), Some(expected.as_str()));
            assert_eq!(app.store.directory.selected(), Some(group_id.as_str()));
            assert_eq!(app.store.directory.members().len(), 3);
            assert!(ids.iter().all(|id| {
                app.store
                    .directory
                    .members()
                    .iter()
                    .any(|m| m.team_id == group_id && m.account_id == *id)
            }));
        };
        let existing = cx.update(|_, cx| {
            let app = view.read(cx);
            verify(app);
            card_index(app)
        });
        if account == ids[0]
            && existing.is_none()
            && env::var("NIM_TEST_MERGE_SEND").as_deref() == Ok("1")
        {
            let indexes = cx.update(|_, cx| {
                samples.each_ref().map(|text| {
                    view.read(cx)
                        .store
                        .messages
                        .rows()
                        .iter()
                        .position(|r| {
                            r.source.sender_id == ids[0]
                                && &r.text == text
                                && r.source.message_type == nim::MessageType::Text
                        })
                        .unwrap()
                })
            });
            right_click(cx, &format!("bubble-{}", indexes[0]));
            click(cx, "msg-multi");
            click(cx, &format!("select-message-{}", indexes[1]));
            click(cx, "multi-forward");
            click(cx, "forward-teams");
            let target = ui::targets::snapshot()
                .into_iter()
                .find(|t| t.key.starts_with("forward-target-") && t.label == group_name)
                .unwrap();
            click(cx, &target.key);
            cx.update(|_, cx| {
                let app = view.read(cx);
                verify(app);
                assert_eq!(
                    app.forward_selected.first().unwrap().conversation_id,
                    expected
                );
                assert!(app.forward_comment.is_empty());
                let Some(ForwardSource::Merged(selection)) = &app.forward_source else {
                    panic!()
                };
                let selected = selection.resolve(&app.store.messages).unwrap();
                assert!(selected.iter().map(|r| &r.text).eq(samples.iter()));
                assert!(
                    selected
                        .iter()
                        .all(|r| r.source.sender_id == ids[0]
                            && r.source.conversation_id == expected)
                );
            });
            click(cx, "forward-confirm");
            wait(cx, "merge upload completion", &|app| !app.forward_busy);
            cx.update(|_, cx| {
                let app = view.read(cx);
                if app.forward_source.is_some() {
                    let code = app
                        .status
                        .chars()
                        .filter(char::is_ascii_digit)
                        .take(6)
                        .collect::<String>();
                    panic!("merge failed, SDK digits {code}");
                }
            });
        }
        wait(cx, "merge card delivery", &|app| card_index(app).is_some());
        let index = cx.update(|_, cx| card_index(view.read(cx)).unwrap());
        cx.update(|_, cx| {
            view.update(cx, |app, cx| {
                app.message_scroll.scroll_to_item(index);
                cx.notify();
            })
        });
        cx.run_until_parked();
        click(cx, &format!("merge-card-{index}"));
        wait(cx, "merge transcript download", &|app| {
            app.transcripts.last().is_some_and(|t| t.lines.is_some())
        });
        cx.update(|_, cx| {
            let app = view.read(cx);
            let result = app.transcripts.last().unwrap().lines.as_ref().unwrap();
            if let Err(error) = result {
                let host = store::MergeCard::from_message(&app.store.messages.rows()[index].source)
                    .unwrap()
                    .url
                    .parse::<ureq::http::Uri>()
                    .unwrap();
                panic!(
                    "merge download from {}://{} port {:?} failed: {error}",
                    host.scheme_str().unwrap_or_default(),
                    host.host().unwrap_or_default(),
                    host.port_u16()
                );
            }
            assert!(
                result
                    .as_ref()
                    .unwrap()
                    .iter()
                    .map(|r| &r.text)
                    .eq(samples.iter())
            );
        });
        click(cx, "transcript-close");
        println!("PASS GPUI merge transcript contents");
        if let Ok(mode) = env::var("NIM_TEST_IMAGE") {
            assert!(run.chars().all(|c| c.is_ascii_alphanumeric()));
            let filename = format!("Rune {run}.png");
            let photo_index = |app: &ImKitApp| {
                app.store.messages.rows().iter().position(|r| {
                    r.source.sender_id == ids[0]
                        && r.attachment
                            .as_ref()
                            .is_some_and(|a| a.kind == "图片" && a.name == filename)
                })
            };
            let existing = cx.update(|_, cx| photo_index(view.read(cx)));
            if account == ids[0] && mode == "send" && existing.is_none() {
                let root = tempfile::tempdir().unwrap();
                let file = root.path().join(&filename);
                image::RgbImage::from_fn(320, 180, |x, y| image::Rgb([x as u8, y as u8, 240]))
                    .save(&file)
                    .unwrap();
                cx.update(|_, cx| {
                    view.update(cx, |app, cx| {
                        verify(app);
                        assert!(app.store.messages.draft().is_empty());
                        assert!(app.store.messages.composer_label().is_empty());
                        assert!(
                            app.store
                                .messages
                                .pick_attachment("image", file, (320, 180))
                        );
                        cx.notify();
                    })
                });
                cx.run_until_parked();
                assert_eq!(target("pending-file").label, filename);
                click(cx, "send");
                wait(cx, "image upload finished", &|app| {
                    app.store.messages.upload_percent().is_none()
                });
                cx.update(|_, cx| {
                    assert!(view.read(cx).store.messages.picked_filename().is_none())
                });
            }
            wait(cx, "image received", &|app| photo_index(app).is_some());
            let (index, url) = cx.update(|_, cx| {
                view.update(cx, |app, cx| {
                    let index = photo_index(app).unwrap();
                    let image = app.store.messages.rows()[index]
                        .attachment
                        .as_ref()
                        .unwrap();
                    assert_eq!((image.width, image.height), (320, 180));
                    assert!(!image.url.is_empty());
                    app.message_scroll.scroll_to_item(index);
                    cx.notify();
                    (index, image.url.clone())
                })
            });
            cx.run_until_parked();
            let key = format!("preview-attachment-{index}");
            assert_eq!(target(&key).bounds.size.width, px(320.));
            click(cx, &key);
            let start = Instant::now();
            loop {
                cx.run_until_parked();
                let assets = cx.update(|window, cx| {
                    assert!(view.read(cx).preview_attachment.is_some());
                    (
                        window.get_asset::<ui::media::RemoteImage<720>>(&url, cx),
                        window.get_asset::<ui::media::RemoteImage<1600>>(&url, cx),
                    )
                });
                if let (Some(small), Some(large)) = assets {
                    assert!(small.is_some() && large.is_some(), "image asset failed");
                    break;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(20),
                    "timeout at image assets"
                );
                std::thread::sleep(Duration::from_millis(50));
            }
            click(cx, "close-preview");
            println!("PASS GPUI thumbnail and preview");
        }
    }
    // Optional one-message smoke test. Require both an exact group ID and the
    // complete authorized roster. Never send after an uncertain retry.
    if let Ok(group_id) = env::var("NIM_TEST_SEND_GROUP") {
        let expected = model::team_conversation_id(&account, &group_id);
        let marker = format!("Rune 窗口发送验收 · {}", env::var("NIM_TEST_RUN").unwrap());
        let received = |app: &ImKitApp| {
            app.store.messages.selected() == Some(expected.as_str())
                && app.store.messages.rows().iter().any(|m| {
                    m.source.sender_id == ids[0]
                        && m.text == marker
                        && m.source.sending_state != Some(nim::MessageSendingState::Failed)
                        && m.source.sending_state != Some(nim::MessageSendingState::Sending)
                })
        };
        let already_sent = cx.update(|_, cx| {
            let app = view.read(cx);
            assert_eq!(app.store.messages.selected(), Some(expected.as_str()));
            assert_eq!(app.store.directory.selected(), Some(group_id.as_str()));
            assert_eq!(app.store.directory.members().len(), 3);
            assert!(ids.iter().all(|id| {
                app.store
                    .directory
                    .members()
                    .iter()
                    .any(|m| m.team_id == group_id && m.account_id == *id)
            }));
            app.store.messages.rows().iter().any(|m| m.text == marker)
        });
        if account == ids[0] && !already_sent {
            click(cx, "message-composer");
            cx.simulate_input(&marker);
            cx.update(|_, cx| {
                let app = view.read(cx);
                assert_eq!(app.store.messages.selected(), Some(expected.as_str()));
                assert_eq!(app.store.messages.draft(), marker);
            });
            click(cx, "send");
        }
        wait(cx, "group send and delivery", &received);
        assert!(!target("send").enabled);
    }
    let key = ui::targets::snapshot()
        .into_iter()
        .find(|t| t.key.starts_with("conversation-") && t.label == *friend)
        .unwrap()
        .key;
    click(cx, &key);
    wait(cx, "restored draft", &|app| {
        app.store.messages.draft() == "draft"
            && app.store.messages.selected() == Some(direct.as_str())
    });
    click(cx, "header-add-button");
    click(cx, "add-menu-team");
    click(cx, "pick-member-0");
    click(cx, "team-avatar-3");
    assert!(target("confirm-create-team").enabled);
    click(cx, "cancel-create-team");
    println!("PASS GPUI group picker and cancel");
    click(cx, "header-add-button");
    click(cx, "add-menu-discussion");
    cx.simulate_input(friend);
    click(cx, "pick-member-0");
    assert!(target("confirm-create-team").enabled);
    click(cx, "cancel-create-team");
    click(cx, "search-input");
    cx.simulate_input(&group_name);
    assert_eq!(target("directory-result-0").label, group_name);
    click(cx, "directory-result-0");
    wait(cx, "directory search and group navigation", &|app| {
        !app.search_open
            && app
                .store
                .messages
                .rows()
                .iter()
                .any(|m| m.text.contains("群聊同步验收"))
    });
    click(cx, "search-input");
    cx.simulate_input("群聊同步验收");
    cx.simulate_keystrokes("enter");
    wait(cx, "global message search", &|app| {
        app.store
            .messages
            .search_results()
            .iter()
            .any(|r| r.id == hit)
    });
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    click(cx, "search-input");
    cx.simulate_input(friend);
    click(cx, "directory-result-0");
    wait(cx, "friend search and draft recovery", &|app| {
        app.store.messages.selected() == Some(&direct) && app.store.messages.draft() == "draft"
    });
    if account == ids[0] && env::var("NIM_TEST_RECALL").as_deref() == Ok("1") {
        let fixture = format!("Rune 撤回再编辑验收 · {}", uuid::Uuid::new_v4().simple());
        click(cx, "message-composer");
        cx.simulate_keystrokes("cmd-a");
        cx.simulate_input(&fixture);
        click(cx, "send");
        wait(cx, "revoke fixture delivered", &|app| {
            app.store.messages.rows().iter().any(|m| {
                m.is_self
                    && m.text == fixture
                    && m.source.sending_state == Some(nim::MessageSendingState::Succeeded)
            })
        });
        let (index, id) = cx.update(|_, cx| {
            let rows = view.read(cx).store.messages.rows();
            let i = rows
                .iter()
                .position(|m| m.is_self && m.text == fixture && m.source.conversation_id == direct)
                .unwrap();
            (i, rows[i].id.clone())
        });
        right_click(cx, &format!("bubble-{index}"));
        click(cx, "msg-revoke");
        cx.update(|_, cx| assert!(view.read(cx).confirm_action.is_none()));
        wait(cx, "revoke acknowledged", &|app| {
            app.store.messages.can_reedit(&id)
        });
        wait(cx, "recall preview", &|app| {
            app.store
                .conversations
                .get(&direct)
                .is_some_and(|row| row.subtitle == "撤回了一条消息" && !row.outgoing_receipt)
        });
        click(cx, "search-input");
        cx.simulate_input(&group_name);
        click(cx, "directory-result-0");
        wait(cx, "leave recalled chat", &|app| {
            app.store.messages.selected() != Some(&direct)
        });
        click(cx, "search-input");
        cx.simulate_input(friend);
        click(cx, "directory-result-0");
        wait(cx, "return to recalled chat", &|app| {
            app.store.messages.selected() == Some(&direct)
                && app.store.messages.can_reedit(&id)
                && app.store.messages.rows().len() > 1
        });
        let index = cx.update(|_, cx| view.read(cx).store.messages.visible_index(&id).unwrap());
        click(cx, &format!("reedit-{index}"));
        wait(cx, "recalled text restored", &|app| {
            app.store.messages.draft() == fixture && app.store.messages.composer_label().is_empty()
        });
        println!("PASS GPUI recall preview, revisit and reedit");
        if env::var("NIM_TEST_REEDIT_SEND").as_deref() == Ok("1") {
            let updated = format!("{fixture} 已修改");
            click(cx, "message-composer");
            cx.simulate_keystrokes("end");
            cx.simulate_input(" 已修改");
            cx.update(|_, cx| {
                let app = view.read(cx);
                assert_eq!(app.store.messages.selected(), Some(direct.as_str()));
                assert_eq!(app.store.messages.draft(), updated);
            });
            click(cx, "send");
            wait(cx, "reedited message delivered", &|app| {
                app.store.messages.rows().iter().any(|m| {
                    m.is_self
                        && m.text == updated
                        && m.id != id
                        && m.shows_receipt()
                        && m.source.thread_reply.is_none()
                })
            });
        }
        if env::var("NIM_TEST_REEDIT_TIMER").as_deref() == Ok("1") {
            assert!(target(&format!("reedit-{index}")).enabled);
            let started = Instant::now();
            while started.elapsed() < Duration::from_secs(125) {
                std::thread::sleep(Duration::from_millis(200));
                cx.run_until_parked();
                if !cx.update(|_, cx| view.read(cx).recall_timer_pending) {
                    break;
                }
            }
            cx.update(|_, cx| {
                let app = view.read(cx);
                assert!(!app.recall_timer_pending);
                assert!(app.store.messages.get(&id).unwrap().recalled);
                assert!(!app.store.messages.can_reedit(&id));
            });
            assert!(
                !ui::targets::snapshot()
                    .iter()
                    .any(|t| t.key == format!("reedit-{index}"))
            );
            println!(
                "PASS GPUI reedit expired after {}s",
                started.elapsed().as_secs()
            );
        }
    }
    if account == ids[0] && env::var("NIM_TEST_COLLECTION").as_deref() == Ok("1") {
        let fixture = format!("Rune 收藏验收 · {}", uuid::Uuid::new_v4().simple());
        click(cx, "message-composer");
        cx.simulate_keystrokes("cmd-a");
        cx.simulate_input(&fixture);
        click(cx, "send");
        wait(cx, "collection fixture delivered", &|app| {
            app.store.messages.rows().iter().any(|m| {
                m.is_self
                    && m.text == fixture
                    && m.source.sending_state == Some(nim::MessageSendingState::Succeeded)
            })
        });
        let index = cx.update(|_, cx| {
            view.read(cx)
                .store
                .messages
                .rows()
                .iter()
                .position(|m| m.is_self && m.text == fixture && m.source.conversation_id == direct)
                .unwrap()
        });
        right_click(cx, &format!("bubble-{index}"));
        assert_eq!(target("msg-favorite").label, "收藏");
        click(cx, "msg-favorite");
        wait(cx, "collection created", &|app| {
            app.store
                .collections
                .rows()
                .iter()
                .any(|r| r.text == fixture)
        });
        cx.update(|_, cx| assert!(view.read(cx).status == "已收藏"));
        click(cx, "nav-collections");
        wait(cx, "collection refreshed", &|app| {
            !app.store.collections.loading()
                && app
                    .store
                    .collections
                    .rows()
                    .iter()
                    .any(|r| r.text == fixture)
        });
        let (i, key) = cx.update(|_, cx| {
            let rows = view.read(cx).store.collections.rows();
            let i = rows.iter().position(|r| r.text == fixture).unwrap();
            (i, rows[i].source.collection_id.clone())
        });
        click(cx, &format!("collection-more-{i}"));
        click(cx, "collection-forward");
        click(cx, "forward-friends");
        click(cx, "forward-search-input");
        cx.simulate_input(&ids[1]);
        click(cx, "forward-target-0");
        cx.update(|_, cx| {
            let app = view.read(cx);
            assert!(matches!(&app.forward_source,Some(ForwardSource::Collection(k)) if k==&key));
            assert_eq!(app.forward_selected.len(), 1);
            assert_eq!(
                app.forward_selected[0].conversation_id,
                p2p_conversation_id(&account, &ids[1])
            );
        });
        click(cx, "forward-confirm");
        wait(cx, "collection forwarded", &|app| {
            app.forward_source.is_none() && app.status == "转发成功"
        });
        click(cx, &format!("collection-more-{i}"));
        click(cx, "collection-delete");
        cx.update(|_, cx| {
            let app = view.read(cx);
            assert!(
                matches!(&app.confirm_action,Some(ConfirmAction::DeleteCollection(k)) if k==&key)
            );
            assert!(
                app.store
                    .collections
                    .get(&key)
                    .is_some_and(|r| r.text == fixture)
            );
        });
        click(cx, "confirm-ok");
        wait(cx, "only fixture removed", &|app| {
            app.store.collections.get(&key).is_none() && app.status == "删除成功"
        });
    }
    if env::var("NIM_TEST_ROBOTS").as_deref() == Ok("1") {
        click(cx, "nav-contacts");
        click(cx, "robots");
        wait(cx, "robot list", &|app| {
            !app.store.robots.loading() && !app.store.robots.failed()
        });
        if cx.update(|_, cx| view.read(cx).store.robots.rows().len() < 10) {
            click(cx, "robot-create");
            cx.simulate_input("临时名称");
            click(cx, "robot-cancel");
            println!("PASS GPUI robot creation cancelled");
        }
    }
    cx.update(|_, cx| {
        view.update(cx, |app, _| {
            app.subscriptions.take();
            app.sdk_initialized = false;
        })
    });
    sdk::logout();
}

fn right_click(cx: &mut VisualTestContext, key: &str) {
    let at = target(key).bounds.center();
    cx.simulate_mouse_down(at, MouseButton::Right, Default::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Default::default());
    cx.run_until_parked();
}

#[gpui::test]
fn chat_menus_and_composer_use_the_intended_target(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "conversation-0");
    let selected = cx.update(|_, cx| view.read(cx).store.messages.selected().unwrap().to_owned());
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.store.messages.apply_messages(vec![Message {
                conversation_id: selected.clone(),
                message_client_id: "m".into(),
                message_type: nim::MessageType::Text,
                sender_id: "me".into(),
                is_self: true,
                text: "旧消息".into(),
                ..Default::default()
            }]);
            cx.notify();
        })
    });
    cx.run_until_parked();
    right_click(cx, "conversation-1");
    assert!(target("conversation-pin").enabled);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.store.messages.selected(), Some(selected.as_str()));
        assert!(
            matches!(&app.chat_popup, Some((ChatPopup::Conversation(id), _)) if id != &selected)
        );
    });
    click(cx, "conversation-groups");
    click(cx, "message-composer");
    cx.simulate_input("首尾");
    cx.simulate_keystrokes("left");
    click(cx, "emoji-picker");
    click(cx, "emoji-0");
    cx.update(|_, cx| assert_eq!(view.read(cx).store.messages.draft(), "首[大笑]尾"));
    right_click(cx, "bubble-0");
    click(cx, "msg-reply");
    click(cx, "cancel-reply");
    right_click(cx, "bubble-0");
    click(cx, "msg-edit");
    cx.update(|_, cx| assert_eq!(view.read(cx).store.messages.draft(), "旧消息"));
    click(cx, "cancel-reply");
    cx.update(|_, cx| assert_eq!(view.read(cx).store.messages.draft(), "首[大笑]尾"));
    click(cx, "chat-history");
    click(cx, "message-search-input");
    cx.simulate_input("旧");
    click(cx, "history-close");
    cx.update(|_, cx| assert!(view.read(cx).message_search.is_empty()));
    right_click(cx, "bubble-0");
    click(cx, "msg-forward");
    cx.update(|_, cx| assert!(view.read(cx).forward_source.is_some()));
    click(cx, "forward-cancel");
    cx.update(|_, cx| assert!(view.read(cx).forward_source.is_none()));
}

#[gpui::test]
fn bubble_hover_picker_and_reaction_counts_follow_the_message(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "conversation-0");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let chat = &mut app.store.messages;
            let id = chat.selected().unwrap().to_owned();
            chat.apply_messages(
                (0..2)
                    .map(|i| Message {
                        conversation_id: id.clone(),
                        message_client_id: i.to_string(),
                        sender_id: "alice".into(),
                        text: "看看[大笑]".into(),
                        message_type: nim::MessageType::Text,
                        ..Default::default()
                    })
                    .collect(),
            );
            chat.set_comment(&id, "0", "alice".into(), 45, true);
            chat.set_comment(&id, "0", "me".into(), 45, true);
            chat.set_comment(&id, "0", "alice".into(), 18, true);
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert_eq!(target("reaction-0-45").label, "[赞] 2 已参与");
    assert_eq!(target("reaction-0-18").label, "[笑哭] 1");
    let hover = |cx: &mut VisualTestContext, key: &str| {
        cx.simulate_mouse_move(target(key).bounds.center(), None, Default::default());
        cx.run_until_parked();
    };
    let before = target("bubble-1").bounds;
    hover(cx, "bubble-1");
    let toolbar = target("hover-actions").bounds;
    assert_eq!(toolbar.bottom(), before.top());
    assert_eq!(toolbar.size.height, px(36.));
    assert_eq!(target("hover-forward").bounds.size.width, px(26.));
    hover(cx, "hover-react");
    assert_eq!(target("bubble-1").bounds, before);
    click(cx, "hover-react");
    assert_eq!(target("react-45").label, "[赞]");
    assert_eq!(target("react-45").bounds.size.width, px(30.));
    assert_eq!(target("react-71").label, "[眼睛]");
    cx.update(|_, cx| {
        assert!(matches!(&view.read(cx).chat_popup, Some((ChatPopup::Reaction(id),_)) if id=="1"))
    });
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    click(cx, "add-reaction-0");
    cx.update(|_, cx| {
        assert!(matches!(&view.read(cx).chat_popup, Some((ChatPopup::Reaction(id),_)) if id=="0"))
    });
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    hover(cx, "bubble-1");
    click(cx, "hover-reply");
    cx.update(|_, cx| assert!(!view.read(cx).store.messages.composer_label().is_empty()));
    click(cx, "cancel-reply");
    hover(cx, "bubble-1");
    click(cx, "hover-more");
    click(cx, "msg-multi");
    hover(cx, "bubble-0");
    assert!(!target("reaction-0-45").enabled);
    assert!(
        ui::targets::snapshot()
            .iter()
            .all(|t| t.key != "hover-actions")
    );
}

#[gpui::test]
fn global_search_without_an_open_chat(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "search-input");
    cx.simulate_input("历史");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let chat = &mut app.store.messages;
            let query = chat.begin_search("历史", true).unwrap();
            chat.finish_search(
                query,
                Ok((
                    vec![Message {
                        conversation_id: p2p_conversation_id("me", "alice"),
                        text: "历史".into(),
                        message_client_id: "history".into(),
                        ..Default::default()
                    }],
                    String::new(),
                )),
            );
            cx.notify();
        })
    });
    cx.run_until_parked();
    click(cx, "search-result-0");
    cx.update(|_, cx| {
        let chat = &view.read(cx).store.messages;
        assert_eq!(
            chat.selected(),
            Some(p2p_conversation_id("me", "alice").as_str())
        );
        assert!(chat.search_results().is_empty());
    });
}

#[gpui::test]
fn settings_and_profile_do_not_overwrite_unsaved_input(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "sidebar-settings");
    click(cx, "settings-open");
    assert!(!target("setting-dnd").enabled);
    click(cx, "setting-cloud-conversation");
    click(cx, "setting-team-manager");
    cx.update(|_, cx| {
        let state = &view.read(cx).store;
        assert_eq!(
            state.settings.preferences.conversations,
            sdk::ConversationMode::Cloud
        );
        assert_eq!(state.conversations.mode(), sdk::ConversationMode::Local);
        assert!(!state.settings.preferences.team_managers);
    });
    click(cx, "setting-cloud-conversation");
    click(cx, "setting-team-manager");
    #[cfg(target_os = "macos")]
    {
        click(cx, "setting-notification");
        cx.update(|_, cx| {
            let notifications = &view.read(cx).store.notifications;
            assert!(!notifications.enabled() && !notifications.pending());
        });
    }
    click(cx, "setting-cloud-search");
    cx.update(|_, cx| assert!(view.read(cx).store.settings.cloud_search()));
    click(cx, "setting-cloud-search");
    cx.update(|_, cx| assert!(!view.read(cx).store.settings.cloud_search()));
    click(cx, "close-settings-modal");
    click(cx, "sidebar-profile");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let old = app.store.settings.profile().clone();
            app.store.settings.set_profile(Profile {
                name: "用户".into(),
                sign: "签名".into(),
                ..Default::default()
            });
            app.sync_profile(&old, cx);
        })
    });
    cx.run_until_parked();
    click(cx, "profile-name");
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("正在编辑");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let old = app.store.settings.profile().clone();
            app.store.settings.set_profile(Profile {
                name: "同步昵称".into(),
                sign: "同步签名".into(),
                ..Default::default()
            });
            app.sync_profile(&old, cx);
            assert_eq!(app.text_inputs["profile-name"].read(cx).value(), "正在编辑");
            assert_eq!(app.text_inputs["profile-sign"].read(cx).value(), "同步签名");
        })
    });
    click(cx, "profile-gender");
    click(cx, "gender-2");
    click(cx, "profile-email");
    cx.simulate_input("example@example.test");
    click(cx, "profile-mobile");
    cx.simulate_input("55abc51234567890");
    cx.update(|_, cx| assert_eq!(view.read(cx).profile_mobile, "55512345678"));
    click(cx, "cancel-profile");
    click(cx, "sidebar-profile");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.profile_name, "同步昵称");
        assert_eq!(app.profile_gender, 0);
        assert!(app.profile_email.is_empty() && app.profile_mobile.is_empty());
    });
    cx.simulate_keystrokes("escape");
    cx.update(|_, cx| assert!(!view.read(cx).profile_open));
}

#[gpui::test]
fn previous_session_cannot_write_after_relogin(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.run_request(cx, async { "late" }, |app, value, _| {
                app.store.directory.set_blocked(value.into(), true);
            });
            app.store.reset();
            app.store.login(sdk::LoginResult {
                account: "me".into(),
                ..Default::default()
            });
        })
    });
    cx.run_until_parked();
    cx.update(|_, cx| assert!(view.read(cx).store.directory.block_list().is_empty()));
}

#[gpui::test]
fn multi_select_forward_cancel_and_recall(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "conversation-0");
    click(cx, "message-composer");
    cx.simulate_input("草稿");
    cx.update(|_,cx|view.update(cx,|app,cx|{
        let id=app.store.messages.selected().unwrap().to_owned();
        app.store.messages.apply_messages((0..3).map(|i| Message{
            sender_id:"alice".into(),conversation_id:id.clone(),message_client_id:i.to_string(),
            create_time:i+1,
            message_type:if i==2 {nim::MessageType::Custom}else{nim::MessageType::Text},
            text:if i==2 {r#"{"type":101,"data":{"sessionName":"测试","abstracts":[{"senderNick":"alice","content":"消息"}]}}"#.into()}else{format!("消息{i}")},
            ..Default::default()
        }).collect());
        cx.notify();
    }));
    cx.run_until_parked();
    assert_eq!(target("merge-card-2").bounds.size.width + px(2.), px(260.));
    click(cx, "merge-card-2");
    click(cx, "transcript-close");
    right_click(cx, "bubble-1");
    click(cx, "msg-multi");
    click(cx, "select-message-0");
    cx.update(|_, cx| assert_eq!(view.read(cx).store.messages.selection().unwrap().len(), 2));
    click(cx, "multi-forward");
    assert!(!target("forward-confirm").enabled);
    click(cx, "forward-friends");
    click(cx, "forward-search-input");
    cx.simulate_input("bob");
    assert_eq!(target("forward-target-0").label, "bob");
    click(cx, "forward-target-0");
    click(cx, "clear-forward");
    click(cx, "forward-teams");
    assert!(target("forward-confirm").enabled);
    click(cx, "forward-search-input");
    cx.simulate_keystrokes("tab tab shift-tab");
    cx.simulate_input("附言");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.forward_selected.first().unwrap().title, "bob");
        assert_eq!(app.forward_comment, "附言");
        assert!(matches!(app.forward_source, Some(ForwardSource::Merged(_))));
    });
    click(cx, "forward-cancel");
    click(cx, "multi-individual");
    click(cx, "forward-friends");
    click(cx, "forward-target-0");
    click(cx, "forward-target-1");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.forward_selected.len(), 2);
        assert!(matches!(
            app.forward_source,
            Some(ForwardSource::Individual(_))
        ));
    });
    click(cx, "unselect-target-0");
    click(cx, "forward-cancel");
    click(cx, "multi-delete");
    click(cx, "confirm-cancel");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let chat = &mut app.store.messages;
            let id = chat.selected().unwrap().to_owned();
            assert_eq!(chat.rows().len(), 3);
            chat.mark_message_recalled(&id, "0");
            assert_eq!(chat.selection().unwrap().len(), 1);
            cx.notify();
        })
    });
    cx.run_until_parked();
    click(cx, "bubble-2");
    cx.update(|_, cx| assert!(view.read(cx).transcripts.is_empty()));
    cx.simulate_keystrokes("escape");
    cx.update(|_, cx| {
        let chat = &view.read(cx).store.messages;
        assert!(!chat.selecting());
        assert_eq!(chat.draft(), "草稿");
    });
}

#[gpui::test]
fn history_prepend_preserves_visible_message_and_unread_click_returns_to_latest(
    cx: &mut TestAppContext,
) {
    let (view, cx) = shell(cx);
    click(cx, "conversation-0");
    let conversation =
        cx.update(|_, cx| view.read(cx).store.messages.selected().unwrap().to_owned());
    let row = |i: u64| Message {
        conversation_id: conversation.clone(),
        message_client_id: i.to_string(),
        create_time: i,
        sender_id: "alice".into(),
        text: format!(
            "历史消息 {i}{}",
            if i.is_multiple_of(3) {
                "\n第二行"
            } else {
                ""
            }
        ),
        ..Default::default()
    };
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let chat = &mut app.store.messages;
            chat.accept_latest(chat.revision(), (101..=200).map(row).collect());
            cx.notify();
        })
    });
    cx.run_until_parked();
    let position = cx.update(|_, cx| view.read(cx).message_scroll.bounds().center());
    cx.simulate_mouse_move(position, None, Default::default());
    cx.simulate_event(gpui::ScrollWheelEvent {
        position,
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-115.))),
        ..Default::default()
    });
    cx.run_until_parked();
    let before = cx.update(|_, cx| view.read(cx).current_reading_position().unwrap());
    let index = before.0.parse::<usize>().unwrap() - 101;
    let bubble = target(&format!("bubble-{}", index + 1)).bounds;
    assert_ne!(before.1, ui::scroll::Placement::Top(px(0.)));
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let request = app
                .store
                .messages
                .begin_page(nim::QueryDirection::Desc)
                .unwrap();
            let position = app.current_reading_position();
            assert!(
                app.store
                    .messages
                    .finish_page(request, Ok((1..=100).map(row).collect()))
                    .unwrap()
            );
            app.reading_position = position;
            cx.notify();
        })
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.current_reading_position().unwrap(), before);
        assert!(!app.near_latest());
    });
    assert_eq!(target(&format!("bubble-{}", index + 101)).bounds, bubble);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.store.messages.apply_messages(vec![row(201)]);
            app.on_incoming_message(cx);
        })
    });
    cx.run_until_parked();
    assert_eq!(target(&format!("bubble-{}", index + 101)).bounds, bubble);
    let tip = target("new-messages");
    assert_eq!(tip.label, "您收到了新消息");
    cx.update(|_, cx| {
        let scroll = &view.read(cx).message_scroll;
        assert_eq!(tip.bounds.center().x, scroll.bounds().center().x);
        assert_eq!(tip.bounds.size.height, px(36.));
    });
    click(cx, "new-messages");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.unread_below && app.near_latest());
    });
    assert!(target("bubble-200").enabled);
}

#[gpui::test]
fn virtual_lists_keep_hit_targets_and_anchors_across_pages(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.store
                .conversations
                .replace((0..1000).map(|i| ConversationRow {
                    id: p2p_conversation_id("me", &format!("peer{i}")),
                    title: format!("会话 {i}"),
                    updated_at: 2000 - i,
                    ..Default::default()
                }));
            cx.notify();
        })
    });
    cx.run_until_parked();
    let position = target("conversation-1").bounds.center();
    cx.simulate_mouse_move(position, None, Default::default());
    cx.simulate_event(gpui::ScrollWheelEvent {
        position,
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-6500.))),
        ..Default::default()
    });
    cx.run_until_parked();
    assert_eq!(target("conversation-101").label, "会话 101");
    click(cx, "conversation-101");
    let chat = p2p_conversation_id("me", "peer101");
    let row = |i: u64| Message {
        conversation_id: chat.clone(),
        message_client_id: i.to_string(),
        sender_id: "peer101".into(),
        create_time: i,
        text: if i.is_multiple_of(3) {
            "第一行\n第二行".into()
        } else {
            format!("消息 {i}")
        },
        ..Default::default()
    };
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let store = &mut app.store.messages;
            assert_eq!(store.selected(), Some(chat.as_str()));
            store.accept_latest(store.revision(), (101..=1100).map(row).collect());
            cx.notify();
        })
    });
    cx.run_until_parked();
    let first = target("bubble-0").bounds;
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.reading_position = app.current_reading_position();
            let store = &mut app.store.messages;
            store.accept_history(store.revision(), (1..=100).map(row).collect());
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert_eq!(target("bubble-100").bounds, first);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.reading_position = Some(("850".to_owned(), ui::scroll::Placement::Center));
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert!(target("bubble-849").enabled);
    cx.update(|_, cx| {
        let scroll = &view.read(cx).message_scroll;
        assert_eq!(
            scroll.bounds_for_item(849).unwrap().center().y,
            scroll.bounds().center().y
        );
        assert!(!scroll.near_bottom(px(50.)));
    });
    click(cx, "conversation-102");
    assert!(
        !ui::targets::snapshot()
            .iter()
            .any(|t| t.key.starts_with("bubble-"))
    );
}

#[gpui::test]
fn wheel_to_latest_marks_read_without_switching_chats(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "conversation-0");
    let message = |chat: &str, i: u64| Message {
        conversation_id: chat.to_string(),
        message_client_id: i.to_string(),
        sender_id: "alice".into(),
        create_time: i,
        text: format!("来自好友的消息 {i}"),
        ..Default::default()
    };
    let chat = cx.update(|_, cx| view.read(cx).store.messages.selected().unwrap().to_owned());
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.store
                .messages
                .apply_messages((1..=30).map(|i| message(&chat, i)).collect());
            cx.notify();
        })
    });
    cx.run_until_parked();
    let receive = |app: &mut ImKitApp, i, cx: &mut Context<ImKitApp>| {
        let event = nim::MessageEvent::ReceiveMessages(vec![message(&chat, i)]);
        let effect = app
            .store
            .apply(store::events::Event::Message(Box::new(event)));
        assert!(matches!(effect, store::events::Effect::ReadSelected));
        app.on_incoming_message(cx);
    };
    let position = cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            receive(app, 31, cx);
            app.message_scroll.bounds().center()
        })
    });
    cx.run_until_parked();
    assert!(target("new-messages").enabled);
    cx.simulate_mouse_move(position, None, Default::default());
    cx.simulate_event(gpui::ScrollWheelEvent {
        position,
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-5000.))),
        ..Default::default()
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            assert!(app.near_latest());
            assert!(!app.unread_below);
            receive(app, 32, cx);
        })
    });
    cx.run_until_parked();
    assert!(target("bubble-31").enabled);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.near_latest() && !app.unread_below);
        assert_eq!(app.store.messages.selected(), Some(chat.as_str()));
    });
}

#[gpui::test]
fn history_drawer_search_clear_and_jump(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "conversation-0");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let conversation_id = app.store.messages.selected().unwrap().to_string();
            app.store.messages.apply_messages(
                (1..=45)
                    .map(|i| Message {
                        conversation_id: conversation_id.clone(),
                        message_client_id: i.to_string(),
                        sender_id: "alice".into(),
                        create_time: i,
                        text: format!("搜索消息 {i}"),
                        ..Default::default()
                    })
                    .collect(),
            );
            cx.notify();
        })
    });
    cx.run_until_parked();
    click(cx, "chat-history");
    let panel = target("history-panel").bounds;
    assert_eq!(panel.size.width, px(360.));
    assert_eq!(panel.top(), px(96.));
    assert_eq!(panel.right(), px(1228.));
    cx.simulate_input("搜索");
    click(cx, "clear-message-search");
    cx.update(|_, cx| assert!(view.read(cx).message_search.is_empty()));
    cx.simulate_keystrokes("escape");
    click(cx, "chat-history");
    cx.simulate_input("消息");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let store = &mut app.store.messages;
            let query = store.begin_search(&app.message_search, false).unwrap();
            let hit = store.get("34").unwrap().source.clone();
            store.finish_search(query, Ok((vec![hit], "more".into())));
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert!(target("history-more").enabled);
    cx.simulate_keystrokes("backspace");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.message_search, "消");
        assert_eq!(app.store.messages.search_keyword(), "消息");
        assert_eq!(app.store.messages.search_results().len(), 1);
    });
    click(cx, "history-result-0");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.message_search_open && app.message_search.is_empty());
        assert_eq!(app.highlighted.as_deref(), Some("34"));
        assert!(app.message_scroll.logical_scroll_top().0 > 0);
        assert!(app.store.messages.search_results().is_empty());
    });
    assert!(target("bubble-33").enabled);
    cx.update(|_, cx| {
        let scroll = &view.read(cx).message_scroll;
        let rect = scroll.bounds_for_item(33).unwrap();
        assert_eq!(rect.center().y, scroll.bounds().center().y);
        assert_eq!(
            target("back-to-bottom").bounds.right(),
            scroll.bounds().right() - px(20.)
        );
    });
    click(cx, "back-to-bottom");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.jumped && app.highlighted.is_none() && app.near_latest());
    });
    click(cx, "chat-history");
    cx.simulate_click(gpui::point(px(620.), px(200.)), Default::default());
    cx.run_until_parked();
    cx.update(|_, cx| assert!(!view.read(cx).message_search_open));
}

#[gpui::test]
fn bot_chat_preserves_multiline_drafts_and_streams(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            for id in ["alpha", "beta"] {
                app.store.directory.upsert(ContactRow {
                    id: id.into(),
                    title: id.into(),
                    kind: "机器人".into(),
                    ..Default::default()
                });
            }
            cx.notify();
        })
    });
    cx.run_until_parked();
    click(cx, "nav-contacts");
    click(cx, "robots");
    click(cx, "contact-0");
    assert!(!target("send-ai-prompt").enabled);
    click(cx, "ai-prompt");
    cx.simulate_input("第一行");
    cx.simulate_keystrokes("shift-enter");
    cx.simulate_input("第二行");
    assert!(target("send-ai-prompt").enabled);
    click(cx, "contact-1");
    assert!(!target("send-ai-prompt").enabled);
    click(cx, "ai-prompt");
    cx.simulate_input("另一个草稿");
    click(cx, "contact-0");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let text = app.text_inputs["ai-prompt"].read(cx).value();
            assert_eq!(text, "第一行\n第二行");
            assert_eq!(app.store.ai.draft("beta"), "另一个草稿");
            app.store.ai.begin("alpha").unwrap();
            app.set_text_input_value("ai-prompt", "", cx);
            app.store.ai.update("alpha", "流式回复".into());
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert!(target("stop-ai").enabled);
    click(cx, "contact-1");
    assert!(target("send-ai-prompt").enabled);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.store.ai.history("alpha")[0].answer, "流式回复");
        assert!(app.store.ai.history("beta").is_empty());
        assert_eq!(app.text_inputs["ai-prompt"].read(cx).value(), "另一个草稿");
    });
}

#[gpui::test]
fn file_pick_does_not_insert_a_path_into_the_draft(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "conversation-0");
    click(cx, "message-composer");
    cx.simulate_input("保留文字");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            assert!(app.store.messages.pick_attachment(
                "image",
                "/tmp/private path/图片 1.png".into(),
                (320, 180)
            ));
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert_eq!(target("pending-file").label, "图片 1.png");
    click(cx, "conversation-1");
    assert!(!target("send").enabled);
    click(cx, "conversation-0");
    click(cx, "remove-file");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.store.messages.picked_filename().is_none());
        assert_eq!(
            app.text_inputs["message-composer"].read(cx).value(),
            "保留文字"
        );
    });
}

#[gpui::test]
fn enter_submits_a_history_search_once(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "conversation-0");
    click(cx, "chat-history");
    cx.simulate_input("消息");
    cx.simulate_keystrokes("enter");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.message_search, "消息");
        assert!(app.store.messages.search_status().is_some());
    });
}

#[gpui::test]
fn cancel_in_flight_upload_restores_file_and_text(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "conversation-0");
    click(cx, "message-composer");
    cx.simulate_input("附件旁的文字");
    let request = cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let chat = &mut app.store.messages;
            assert!(chat.pick_attachment("file", "/tmp/资料.pdf".into(), (0, 0)));
            let request = chat.begin_send().unwrap();
            cx.notify();
            request
        })
    });
    cx.run_until_parked();
    click(cx, "cancel-upload");
    assert!(request.cancelled());
    assert!(
        ui::targets::snapshot()
            .iter()
            .all(|t| t.key != "cancel-upload")
    );
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            assert!(app.store.messages.cancelling_upload());
            assert!(app.store.messages.finish_send(request, None));
            app.sync_composer(cx);
            cx.notify();
        })
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).store.messages.rows()[0].sending_state,
            "发送失败"
        )
    });
    click(cx, "retry-upload-0");
    assert_eq!(target("pending-file").label, "资料.pdf");
    assert!(target("send").enabled);
    cx.update(|_, cx| assert_eq!(view.read(cx).store.messages.draft(), "附件旁的文字"));
}

#[gpui::test]
fn notice_click_routes_once_and_preserves_draft(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "conversation-0");
    click(cx, "message-composer");
    cx.simulate_input("保留的草稿");
    let (key, stale, previous) = cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let previous = app.store.messages.selected().unwrap().to_owned();
            let other = if previous == p2p_conversation_id("me", "alice") {
                "bob"
            } else {
                "alice"
            };
            let id = p2p_conversation_id("me", other);
            app.store.notifications.set(true);
            let mut make_notice = |n: &str| {
                app.store
                    .desktop_notice(
                        &[Message {
                            sender_id: other.into(),
                            conversation_id: id.clone(),
                            message_client_id: n.into(),
                            text: "新消息".into(),
                            ..Default::default()
                        }],
                        false,
                    )
                    .unwrap()
                    .key
            };
            let key = make_notice("1");
            let stale = make_notice("2");
            app.open_notice(key, cx);
            assert_eq!(app.store.messages.selected(), Some(id.as_str()));
            (key, stale, previous)
        })
    });
    cx.run_until_parked();
    click(cx, "conversation-0");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.open_notice(key, cx);
            assert_eq!(app.store.messages.selected(), Some(previous.as_str()));
            assert_eq!(
                app.text_inputs["message-composer"].read(cx).value(),
                "保留的草稿"
            );
            app.store.login(sdk::LoginResult {
                account: "another".into(),
                ..Default::default()
            });
            app.open_notice(stale, cx);
            assert!(app.store.messages.selected().is_none());
        })
    });
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn media_metadata_and_playback_lifecycle(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let video = root.path().join("sample.mp4");
    let cover = root.path().join("cover.png");
    let audio = root.path().join("sample.wav");
    std::fs::write(&video, include_bytes!("../tests/fixtures/silent.mp4")).unwrap();
    let (duration, dimensions) = native::media_info(&video, Some(&cover)).unwrap();
    assert!(duration.abs_diff(1000) < 5, "duration {duration}");
    assert_eq!(dimensions, (160, 96));
    assert_eq!(image::image_dimensions(&cover).unwrap(), dimensions);
    // 1 s of silent mono PCM at 8 kHz, 16 bit.
    let mut wav = b"RIFF".to_vec();
    wav.extend(16036u32.to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend([1, 0, 1, 0]);
    wav.extend(8000u32.to_le_bytes());
    wav.extend(16000u32.to_le_bytes());
    wav.extend([2, 0, 16, 0]);
    wav.extend(b"data");
    wav.extend(16000u32.to_le_bytes());
    wav.resize(16044, 0);
    std::fs::write(&audio, wav).unwrap();
    assert_eq!(native::media_info(&audio, None), Some((1000, (0, 0))));
    let (view, cx) = shell(cx);
    click(cx, "conversation-0");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let chat = &mut app.store.messages;
            let common = Message {
                conversation_id: chat.selected().unwrap().to_owned(),
                sender_id: "alice".into(),
                ..Default::default()
            };
            chat.apply_messages(vec![
                Message {
                    message_type: nim::MessageType::Audio,
                    create_time: 1,
                    message_client_id: "voice".into(),
                    attachment: Some(nim::MessageAttachment::Audio(Box::new(
                        nim::MessageAudioAttachment {
                            path: audio.to_string_lossy().into_owned(),
                            duration: 1000,
                            ..Default::default()
                        },
                    ))),
                    ..common.clone()
                },
                Message {
                    message_type: nim::MessageType::Video,
                    create_time: 2,
                    message_client_id: "movie".into(),
                    attachment: Some(nim::MessageAttachment::Video(Box::new(
                        nim::MessageVideoAttachment {
                            path: video.to_string_lossy().into_owned(),
                            duration,
                            width: 160,
                            height: 96,
                            ..Default::default()
                        },
                    ))),
                    ..common
                },
            ]);
            cx.notify();
        })
    });
    cx.run_until_parked();
    let ready = |cx: &mut VisualTestContext, id: &str| {
        let start = std::time::Instant::now();
        loop {
            cx.run_until_parked();
            if cx.update(|_, cx| {
                view.read(cx)
                    .store
                    .playback
                    .as_ref()
                    .is_some_and(|s| s.id() == id && s.file.is_some())
            }) {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "not ready {id}");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    click(cx, "preview-attachment-0");
    ready(cx, "voice");
    click(cx, "preview-attachment-0");
    cx.update(|_, cx| assert!(view.read(cx).store.playback.is_none()));
    click(cx, "preview-attachment-0");
    click(cx, "preview-attachment-1");
    ready(cx, "movie");
    let panel = target("video-panel").bounds.size;
    assert!(
        (px(798.)..=px(800.)).contains(&panel.width)
            && (px(598.)..=px(600.)).contains(&panel.height),
        "{panel:?}"
    );
    click(cx, "close-preview");
    click(cx, "preview-attachment-1");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    cx.update(|_, cx| assert!(view.read(cx).store.playback.is_none()));
    click(cx, "preview-attachment-0");
    click(cx, "nav-contacts");
    cx.update(|_, cx| assert!(view.read(cx).store.playback.is_none()));
}

#[gpui::test]
fn photo_preview_zooms_clamps_and_closes_on_recall(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "conversation-0");
    let chat = cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let id = app.store.messages.selected().unwrap().to_owned();
            app.store.messages.apply_messages(vec![Message {
                message_type: nim::MessageType::Image,
                conversation_id: id.clone(),
                message_client_id: "photo".into(),
                sender_id: "alice".into(),
                attachment: Some(nim::MessageAttachment::Image(Box::new(
                    nim::MessageImageAttachment {
                        path: "/tmp/preview-sample.png".into(),
                        width: 320,
                        height: 180,
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }]);
            cx.notify();
            id
        })
    });
    cx.run_until_parked();
    click(cx, "preview-attachment-0");
    let panel = target("photo-panel").bounds;
    assert_eq!(panel.size, size(px(900.), px(640.)));
    assert_eq!(panel.top(), px(80.));
    assert_eq!(
        target("preview-photo").bounds.size,
        size(px(320.), px(180.))
    );
    assert_eq!(target("photo-zoom-in").bounds.size, size(px(40.), px(40.)));
    click(cx, "photo-zoom-in");
    assert_eq!(
        target("preview-photo").bounds.size,
        size(px(352.), px(198.))
    );
    click(cx, "preview-photo");
    for _ in 0..9 {
        click(cx, "photo-zoom-out");
    }
    assert!(!target("photo-zoom-out").enabled);
    assert_eq!(target("preview-photo").bounds.size, size(px(64.), px(36.)));
    click(cx, "close-preview");
    click(cx, "preview-attachment-0");
    assert_eq!(
        target("preview-photo").bounds.size,
        size(px(320.), px(180.))
    );
    for _ in 0..20 {
        click(cx, "photo-zoom-in");
    }
    assert!(!target("photo-zoom-in").enabled);
    assert!(target("preview-download").enabled);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.store.messages.mark_message_recalled(&chat, "photo");
            cx.notify();
        })
    });
    cx.run_until_parked();
    cx.update(|_, cx| assert!(view.read(cx).preview_attachment.is_none()));
}

#[gpui::test]
fn collection_menu_forwards_the_selected_item_and_confirms_removal(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let data = &mut app.store.collections;
            let first = data.begin(false).unwrap();
            let rows = [
                ("text", 0, "带表情[大笑]"),
                ("voice", 2, ""),
                ("other", 0, "第二条文字"),
            ]
            .into_iter()
            .map(|(id, kind, text)| {
                let msg = serde_json::json!({"8":kind,"9":text,"11":id,"2":"alice"}).to_string();
                nim::Collection {
                    collection_id: id.into(),
                    collection_data: serde_json::json!({"message":msg,"senderName":"甲"})
                        .to_string(),
                    ..Default::default()
                }
            })
            .collect();
            data.finish(
                first,
                Some(nim::CollectionListResult {
                    collection_list: rows,
                    total_count: 3,
                }),
            );
            cx.notify();
        })
    });
    click(cx, "nav-collections");
    click(cx, "collection-more-1");
    assert!(
        ui::targets::snapshot()
            .iter()
            .all(|t| t.key != "collection-forward")
    );
    click(cx, "collection-delete");
    cx.update(|_,cx|assert!(matches!(&view.read(cx).confirm_action,Some(ConfirmAction::DeleteCollection(id)) if id=="voice")));
    click(cx, "confirm-cancel");
    click(cx, "collection-more-2");
    click(cx, "collection-forward");
    assert!(!target("forward-confirm").enabled);
    click(cx, "forward-target-0");
    assert!(target("forward-confirm").enabled);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(matches!(&app.forward_source,Some(ForwardSource::Collection(id)) if id=="other"));
        let Some(store::ForwardRequest::Single(m)) = app.store.collections.forward("other") else {
            panic!()
        };
        assert_eq!(m.text, "第二条文字");
    });
    click(cx, "forward-cancel");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.page, Page::Collections);
        assert!(app.store.messages.selected().is_none());
        assert_eq!(app.store.collections.rows().len(), 3);
    });
}

#[gpui::test]
fn direct_settings_prefills_peer_without_touching_the_chat(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "conversation-0");
    click(cx, "message-composer");
    cx.simulate_input("聊天草稿");
    click(cx, "chat-settings");
    let bounds = target("settings-drawer").bounds;
    assert_eq!(bounds.size.width, px(360.));
    assert_eq!(bounds.top(), px(96.));
    assert_eq!(bounds.right(), px(1280. - 52.));
    click(cx, "chat-add-member");
    cx.update(|_, cx| {
        let app = view.read(cx);
        let peer = parse_conversation_id(app.store.messages.selected().unwrap())
            .unwrap()
            .1;
        assert_eq!(app.create_team_selected, [peer]);
        assert!(app.chat_settings.is_none());
    });
    click(cx, "cancel-create-team");
    click(cx, "chat-settings");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.store.messages.draft(), "聊天草稿");
        assert!(app.chat_settings.is_none());
    });
}

#[gpui::test]
fn team_settings_drilldown_confirmation_and_role_changes(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    let group = nim::Team {
        team_id: "group".into(),
        name: "测试群".into(),
        owner_account_id: "me".into(),
        member_count: 3,
        ..Default::default()
    };
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let contact = ContactRow::from_team(&group);
            let id = contact.conversation_id("me");
            app.store.conversations.upsert(ConversationRow {
                id: id.clone(),
                title: contact.title.clone(),
                ..Default::default()
            });
            app.store.directory.upsert(contact);
            app.select_conversation(id, cx);
        })
    });
    cx.run_until_parked();
    click(cx, "chat-settings");
    let members = || {
        [
            ("me", TeamMemberRole::Owner),
            ("alice", TeamMemberRole::Manager),
            ("bob", TeamMemberRole::Normal),
        ]
        .into_iter()
        .map(|(id, role)| nim::TeamMember {
            account_id: id.into(),
            team_id: "group".into(),
            member_role: Some(role),
            team_nick: Some(format!("昵称{id}")),
            ..Default::default()
        })
        .collect::<Vec<_>>()
    };
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let rev = app.store.directory.begin_members();
            app.accept_members("group", rev, members(), cx);
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert!(target("settings-pin").enabled && target("settings-mute").enabled);
    click(cx, "team-nick");
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("未保存的群昵称");
    assert!(target("save-nick").enabled);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let rev = app.store.directory.begin_members();
            app.accept_members("group", rev, members(), cx);
            assert_eq!(app.team_nick, "未保存的群昵称");
        })
    });
    click(cx, "team-info");
    assert!(target("team-name").enabled);
    click(cx, "settings-back");
    click(cx, "team-members-page");
    click(cx, "team-member-account");
    cx.simulate_input("bob");
    click(cx, "member-action-2");
    cx.update(|_,cx|assert!(matches!(&view.read(cx).confirm_action,Some(ConfirmAction::ChangeTeam(_,TeamAction::Kick(id))) if id=="bob")));
    click(cx, "confirm-cancel");
    click(cx, "settings-back");
    cx.update(|_, cx| {
        view.update(cx, |app, _| {
            app.store.settings.preferences.team_managers = false
        })
    });
    click(cx, "team-management");
    assert!(
        !ui::targets::snapshot()
            .iter()
            .any(|t| t.key == "edit-managers")
    );
    click(cx, "team-allow-edit");
    assert_eq!(target("permission-manager").label, "群主");
    click(cx, "team-allow-edit");
    click(cx, "settings-back");
    cx.update(|_, cx| {
        view.update(cx, |app, _| {
            app.store.settings.preferences.team_managers = true
        })
    });
    click(cx, "team-management");
    assert!(target("team-allow-invite").enabled);
    assert!(target("team-allow-edit").enabled);
    assert!(target("team-ban-normal").enabled);
    assert!(target("team-allow-at").enabled);
    for id in ["team-consent", "team-approval", "team-allow-top"] {
        assert!(target(id).enabled);
    }
    click(cx, "team-allow-invite");
    assert!(target("permission-manager").enabled && target("permission-all").enabled);
    click(cx, "team-allow-invite");
    for (alias, expected) in [("我的备注", "我的备注"), ("", "昵称alice")] {
        cx.update(|_, cx| {
            view.update(cx, |app, cx| {
                app.store.set_alias("alice", alias.into());
                cx.notify();
            })
        });
        cx.run_until_parked();
        assert_eq!(target("member-card-1").label, expected);
    }
    click(cx, "member-card-1");
    cx.update(|_, cx| assert_eq!(view.read(cx).card.account, "alice"));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    click(cx, "edit-managers");
    assert!(!target("picker-confirm").enabled);
    click(cx, "team-member-account");
    cx.simulate_input("昵称bob");
    assert!(target("member-action-2").enabled);
    assert!(
        !ui::targets::snapshot()
            .iter()
            .any(|t| t.key == "member-action-1")
    );
    click(cx, "clear-member-search");
    assert!(target("member-action-1").enabled);
    click(cx, "member-remove-0");
    assert!(target("picker-confirm").enabled);
    click(cx, "member-action-2");
    click(cx, "picker-cancel");
    click(cx, "member-action-1");
    cx.update(|_,cx|assert!(matches!(&view.read(cx).confirm_action,Some(ConfirmAction::ChangeTeam(_,TeamAction::SetManager(id,false))) if id=="alice")));
    click(cx, "confirm-cancel");
    click(cx, "settings-back");
    click(cx, "team-exit");
    cx.update(|_, cx| {
        assert!(matches!(
            &view.read(cx).confirm_action,
            Some(ConfirmAction::ChangeTeam(_, TeamAction::Dismiss))
        ))
    });
    click(cx, "confirm-cancel");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.store.set_alias("bob", "备注Z".into());
            cx.notify();
        })
    });
    click(cx, "team-transfer");
    assert_eq!(target("settings-drawer").label, "群成员");
    assert!(!target("picker-confirm").enabled);
    click(cx, "team-member-account");
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).text_inputs["team-member-account"]
                .read(cx)
                .placeholder(),
            "搜索群成员"
        )
    });
    cx.simulate_input("备注z");
    assert_eq!(target("member-action-2").label, "备注Z");
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("昵称bob");
    assert!(
        !ui::targets::snapshot()
            .iter()
            .any(|t| t.key.starts_with("member-action-"))
    );
    click(cx, "clear-member-search");
    click(cx, "member-action-1");
    click(cx, "member-remove-0");
    assert!(!target("picker-confirm").enabled);
    click(cx, "member-action-1");
    click(cx, "member-action-2");
    assert_eq!(target("member-remove-0").label, "备注Z");
    click(cx, "picker-confirm");
    cx.update(|_,cx|view.update(cx,|app,_|{
        assert!(matches!(&app.confirm_action,Some(ConfirmAction::ChangeTeam(_,TeamAction::Transfer(id))) if id=="bob"));
        // Ownership changed on a different client while the dialog was open.
        app.store.directory.upsert(ContactRow::from_team(&nim::Team{owner_account_id:"alice".into(),..group}));
        assert!(app.store.team_request("group",TeamAction::Transfer("bob".into())).is_none());
    }));
    click(cx, "confirm-ok");
    cx.update(|_, cx| assert!(view.read(cx).status.contains("权限已变更")));
    click(cx, "settings-back");
    assert!(
        ui::targets::snapshot()
            .iter()
            .all(|t| !matches!(t.key.as_str(), "team-management" | "team-transfer"))
    );
    click(cx, "settings-drawer-close");
}

#[gpui::test]
fn mention_picker_replaces_only_the_query_and_respects_team_permissions(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let contact = ContactRow::from_team(&nim::Team {
                team_id: "g".into(),
                name: "测试群".into(),
                owner_account_id: "alice".into(),
                server_extension: Some(r#"{"yxAllowAt":"manager"}"#.into()),
                ..Default::default()
            });
            let id = contact.conversation_id("me");
            app.store.directory.upsert(contact);
            app.select_conversation(id.clone(), cx);
            let chat = &mut app.store.messages;
            let revision = chat.begin_roster();
            chat.set_roster(
                &id,
                revision,
                ["me", "alice", "bob"]
                    .iter()
                    .map(|id| nim::TeamMember {
                        account_id: (*id).into(),
                        team_id: "g".into(),
                        member_role: Some(TeamMemberRole::Normal),
                        ..Default::default()
                    })
                    .collect(),
            );
        })
    });
    cx.run_until_parked();
    click(cx, "message-composer");
    cx.simulate_input("🙂首尾");
    cx.simulate_keystrokes("left");
    cx.simulate_input("@");
    assert_eq!(target("mention-0").label, "alice");
    assert_eq!(target("mention-1").label, "bob");
    cx.simulate_keystrokes("down enter");
    cx.update(|_, cx| assert_eq!(view.read(cx).store.messages.draft(), "🙂首@bob 尾"));
    cx.simulate_keystrokes("backspace");
    cx.update(|_, cx| assert_eq!(view.read(cx).store.messages.draft(), "🙂首尾"));
    cx.simulate_input("@");
    cx.simulate_keystrokes("down enter");
    cx.simulate_input("@");
    cx.simulate_input("ali");
    assert_eq!(target("mention-0").label, "alice");
    click(cx, "mention-0");
    cx.simulate_input("你好");
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).store.messages.draft(),
            "🙂首@bob @alice 你好尾"
        )
    });
    cx.simulate_input("@");
    cx.simulate_keystrokes("left");
    cx.run_until_parked();
    assert!(ui::targets::snapshot().iter().all(|t| t.key != "mention-0"));
    cx.simulate_input("@");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(ui::targets::snapshot().iter().all(|t| t.key != "mention-0"));
}

#[gpui::test]
fn robot_card_and_topic_column_keep_normal_chats_isolated(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    let parent = p2p_conversation_id("me", "bot_test");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.store.robots.update(store::Robot {
                id: "bot_test".into(),
                name: "测试机器人".into(),
                ..Default::default()
            });
            app.store.conversations.upsert(ConversationRow {
                id: parent.clone(),
                updated_at: 100,
                ..Default::default()
            });
            cx.notify()
        })
    });
    cx.run_until_parked();
    click(cx, "nav-contacts");
    click(cx, "robots");
    click(cx, "robot-create");
    click(cx, "robot-name");
    cx.simulate_input("   ");
    click(cx, "robot-save");
    assert!(target("robot-cancel").enabled);
    click(cx, "robot-cancel");
    click(cx, "robot-0");
    click(cx, "robot-name");
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("未保存更改");
    click(cx, "robot-delete");
    click(cx, "robot-cancel");
    click(cx, "robot-refresh");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    click(cx, "robot-chat");
    assert!(target("topic-start").enabled);
    assert_eq!(target("topic-search").bounds.size.height, px(26.));
    click(cx, "topic-new");
    cx.simulate_input("不会创建实际会话");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            assert_eq!(app.store.robots.get("bot_test").unwrap().name, "测试机器人");
            let s = &mut app.store.messages;
            assert_eq!(s.draft(), "不会创建实际会话");
            assert!(s.topic_list().unwrap().rows().is_empty());
            for (id, name, t) in [("b", "中文🙂", 1), ("a", "a+B [x]", 2)] {
                s.upsert_topic(nim::Topic {
                    conversation_id: parent.clone(),
                    topic_id: id.into(),
                    topic_name: name.into(),
                    create_time: t,
                    ..Default::default()
                });
            }
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert_eq!(target("topic-row-0").bounds.size.height, px(58.));
    click(cx, "topic-search");
    cx.simulate_input("A+b [");
    cx.run_until_parked();
    assert_eq!(target("topic-row-0").label, "a+B [x]");
    assert!(
        !ui::targets::snapshot()
            .iter()
            .any(|t| t.key == "topic-row-1")
    );
    click(cx, "topic-clear");
    click(cx, "topic-row-0");
    click(cx, "message-composer");
    cx.simulate_input("会话一");
    click(cx, "topic-row-1");
    click(cx, "message-composer");
    cx.simulate_input("会话二");
    right_click(cx, "topic-row-1");
    click(cx, "topic-rename");
    click(cx, "topic-name");
    cx.simulate_keystrokes("cmd-a backspace");
    cx.run_until_parked();
    assert!(!target("topic-confirm").enabled);
    cx.simulate_input("重命名");
    assert!(target("topic-confirm").enabled);
    click(cx, "topic-cancel");
    right_click(cx, "topic-row-1");
    click(cx, "topic-delete");
    click(cx, "topic-cancel");
    click(cx, "topic-row-0");
    cx.update(|_, cx| assert_eq!(view.read(cx).store.messages.draft(), "会话一"));
    click(cx, "conversation-1");
    assert!(!ui::targets::snapshot().iter().any(|t| t.key == "topic-new"));
    click(cx, "conversation-0");
    click(cx, "topic-row-1");
    cx.update(|_, cx| assert_eq!(view.read(cx).store.messages.draft(), "会话二"));
}

#[gpui::test]
fn conversation_geometry_status_and_placeholder_do_not_modify_input(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    let direct = p2p_conversation_id("me", "alice");
    let team = model::team_conversation_id("me", "g");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            for (id, name, muted, time) in
                [(&direct, "alice", false, 8), (&team, "测试群", true, 7)]
            {
                app.store.conversations.upsert(ConversationRow {
                    id: id.clone(),
                    title: name.into(),
                    muted,
                    unread: 187,
                    updated_at: time,
                    ..Default::default()
                });
            }
            app.store.apply(store::events::Event::Presence(
                nim::SubscribeEvent::UserStatusChanged(vec![nim::UserStatus {
                    account_id: "alice".into(),
                    status_type: 1,
                    ..Default::default()
                }]),
            ));
            cx.notify()
        })
    });
    cx.run_until_parked();
    let row = target("conversation-0").bounds;
    assert_eq!(row.size.height, px(65.));
    assert_eq!(target("conversation-1").bounds.top() - row.top(), px(65.));
    let badge = target("unread-0");
    assert_eq!(badge.label, "99+");
    assert!(badge.bounds.right() <= row.left() + px(52.));
    assert_eq!(target("unread-1").bounds.size.height, px(10.));
    assert_eq!(target("peer-status-0").label, "(在线)");
    assert!(
        ui::targets::snapshot()
            .iter()
            .all(|t| t.key != "peer-status-1")
    );
    click(cx, "conversation-0");
    click(cx, "message-composer");
    cx.update(|_, cx| {
        let editor = view.read(cx).text_inputs["message-composer"].read(cx);
        assert_eq!(editor.placeholder(), "发送给 alice");
        assert!(editor.value().is_empty() && editor.caret() == Some(0));
    });
    cx.simulate_input("正文🙂");
    cx.update(|_, cx| {
        view.update(cx, |a, cx| {
            a.store.directory.set_alias("alice", "测试昵称".into());
            a.update_chat_placeholder(cx);
        })
    });
    cx.simulate_keystrokes("cmd-z");
    cx.update(|_, cx| {
        let editor = view.read(cx).text_inputs["message-composer"].read(cx);
        assert_eq!(editor.placeholder(), "发送给 测试昵称");
        assert!(editor.value().is_empty());
    });
    click(cx, "conversation-1");
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).text_inputs["message-composer"]
                .read(cx)
                .placeholder(),
            "发送给 测试群"
        )
    });
}

#[gpui::test]
fn markdown_reply_renders_in_chat_and_preserves_message_actions(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "conversation-0");
    let content = "# 标题\n\n**加粗**和[链接](https://example.org/)\n\n|列一|列二|\n|---|---|\n|内容|📷|\n\n~~~rust\nlet n = 1;\n~~~\n\n> 引用";
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let chat = app.store.messages.selected().unwrap().to_owned();
            app.store.messages.apply_messages(vec![Message {
                conversation_id: chat,
                message_client_id: "response".into(),
                sender_id: "alice".into(),
                text: content.into(),
                message_type: nim::MessageType::Text,
                ai_config: Some(nim::MessageAIConfig {
                    ai_status: nim::MessageAIStatus::Response,
                    ..Default::default()
                }),
                ..Default::default()
            }]);
            cx.notify()
        })
    });
    cx.run_until_parked();
    assert!(target("bubble-0").bounds.size.height > px(140.));
    right_click(cx, "bubble-0");
    click(cx, "msg-reply");
    cx.update(|_, cx| {
        let s = &view.read(cx).store.messages;
        assert!(s.composer_label().starts_with("回复"));
        assert_eq!(s.rows()[0].source.text, content);
    });
}

#[gpui::test]
fn header_card_keeps_chat_draft_and_stale_relationships_cancel_safely(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "conversation-0");
    click(cx, "message-composer");
    cx.simulate_input("保持我的草稿");
    click(cx, "chat-header-avatar");
    assert_eq!(target("user-card-panel").bounds.size.width, px(350.));
    assert_eq!(target("user-card-panel").bounds.top(), px(80.));
    click(cx, "card-alias");
    cx.simulate_input("修改备注");
    click(cx, "card-more");
    click(cx, "card-block");
    click(cx, "confirm-cancel");
    click(cx, "card-more");
    click(cx, "card-delete");
    cx.update(|_, cx| {
        view.update(cx, |a, _| {
            assert!(
                matches!(&a.confirm_action,Some(ConfirmAction::DeleteFriend(id)) if id=="alice")
            );
            a.store.directory.remove("alice", "好友");
        })
    });
    click(cx, "confirm-ok");
    assert_eq!(target("card-action").label, "添加好友");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(target("message-composer").enabled);
    cx.update(|_, cx| {
        assert!(!view.read(cx).card.visible());
        assert_eq!(view.read(cx).store.messages.draft(), "保持我的草稿");
    });
}

#[gpui::test]
fn notices_distinguish_bot_topics_and_dismiss_the_card(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    let chat = p2p_conversation_id("me", "bot_test");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.store.notifications.set(true);
            app.store.robots.update(store::Robot {
                id: "bot_test".into(),
                name: "测试机器人".into(),
                ..Default::default()
            });
            app.select_conversation(chat.clone(), cx);
            for id in ["a", "b"] {
                app.store.messages.upsert_topic(nim::Topic {
                    conversation_id: chat.clone(),
                    topic_id: id.into(),
                    ..Default::default()
                });
            }
            app.open_topic(Some("a"), cx);
        })
    });
    cx.run_until_parked();
    click(cx, "message-composer");
    cx.simulate_input("问题甲");
    let event = |id: &str, key: &str| Message {
        conversation_id: chat.clone(),
        sender_id: "bot_test".into(),
        message_client_id: key.into(),
        topic_refer: Some(nim::TopicRefer {
            topic_id: id.into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    let key = cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            assert!(
                app.store
                    .desktop_notice(&[event("a", "current")], true)
                    .is_none()
            );
            let key = app
                .store
                .desktop_notice(&[event("b", "other")], true)
                .unwrap()
                .key;
            app.open_card("alice".into(), cx);
            key
        })
    });
    cx.run_until_parked();
    assert!(target("card-action").enabled);
    cx.update(|_, cx| view.update(cx, |app, cx| app.open_notice(key, cx)));
    cx.run_until_parked();
    assert!(target("message-composer").enabled);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            assert_eq!(app.store.messages.topic_id(), Some("b"));
            assert!(app.store.messages.draft().is_empty());
            app.open_topic(Some("a"), cx);
            assert_eq!(app.store.messages.draft(), "问题甲");
            let stale = app
                .store
                .desktop_notice(&[event("b", "stale")], true)
                .unwrap()
                .key;
            app.store.messages.remove_topic(&chat, "b");
            app.open_notice(stale, cx);
            assert_eq!(app.store.messages.topic_id(), Some("a"));
            assert!(
                app.store
                    .desktop_notice(&[event("b", "deleted")], true)
                    .is_none()
            );
        })
    });
}

#[gpui::test]
fn conversation_indicators_and_team_read_detail_are_interactive(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    let chat = "me|2|team";
    let direct = "me|1|alice";
    cx.update(|_, cx| {
        view.update(cx, |a, cx| {
            for (id, ty, t, sender) in [
                (direct, nim::ConversationType::P2P, 20, "me"),
                (chat, nim::ConversationType::Team, 30, "bob"),
            ] {
                a.store.conversations.upsert(ConversationRow::from_local(
                    &nim::LocalConversation {
                        conversation_id: id.into(),
                        r#type: ty,
                        unread_count: 1,
                        update_time: t + 10,
                        last_message: Some(nim::LastMessage {
                            sending_state: Some(nim::MessageSendingState::Succeeded),
                            message_type: Some(nim::MessageType::Text),
                            text: "@我 [大笑]".into(),
                            server_extension: Some(r#"{"yxAitMsg":{"me":{"text":"@我"}}}"#.into()),
                            message_refer: Some(nim::MessageRefer {
                                create_time: t,
                                sender_id: sender.into(),
                                message_client_id: "latest".into(),
                                ..Default::default()
                            }),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                ));
            }
            cx.notify()
        })
    });
    cx.run_until_parked();
    assert_eq!(target("conversation-mention-0").label, "[有人@我]");
    assert_eq!(target("conversation-receipt-1").label, "未读");
    assert_eq!(target("conversation-receipt-1").bounds.size.width, px(17.));
    click(cx, "conversation-0");
    let receipt = nim::TeamMessageReadReceipt {
        conversation_id: chat.into(),
        message_client_id: "own".into(),
        read_count: 1,
        unread_count: 1,
        ..Default::default()
    };
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.store.conversations.mark_read(chat);
            app.store.messages.apply_messages(vec![Message {
                conversation_id: chat.into(),
                conversation_type: nim::ConversationType::Team,
                is_self: true,
                message_client_id: "own".into(),
                text: "进度".into(),
                sending_state: Some(nim::MessageSendingState::Succeeded),
                ..Default::default()
            }]);
            for event in [
                nim::MessageEvent::ReceiveP2PMessageReadReceipts(vec![
                    nim::P2PMessageReadReceipt {
                        conversation_id: direct.into(),
                        timestamp: 20,
                        ..Default::default()
                    },
                ]),
                nim::MessageEvent::ReceiveTeamMessageReadReceipts(vec![receipt.clone()]),
            ] {
                app.store
                    .apply(store::events::Event::Message(Box::new(event)));
            }
            cx.notify()
        })
    });
    cx.run_until_parked();
    assert!(
        ui::targets::snapshot()
            .iter()
            .all(|t| t.key != "conversation-mention-0")
    );
    assert_eq!(target("conversation-receipt-1").label, "已读");
    assert_eq!(target("message-receipt-0").label, "已读1人，未读1人");
    click(cx, "message-receipt-0");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let s = &mut app.store.messages;
            assert!(matches!(
                s.receipt_detail("own"),
                Some(store::ReceiptState::Loading)
            ));
            let stale = s.begin_receipt_detail("own").unwrap();
            let req = s.begin_receipt_detail("own").unwrap();
            s.finish_receipt_detail(
                req,
                Some(nim::TeamMessageReadReceiptDetail {
                    read_receipt: receipt,
                    read_account_list: vec!["alice".into()],
                    unread_account_list: vec!["bob".into()],
                }),
            );
            s.finish_receipt_detail(stale, None);
            cx.notify()
        })
    });
    cx.run_until_parked();
    assert_eq!(target("receipt-read").bounds.size.width, px(150.));
    assert_eq!(target("receipt-unread-0").bounds.size.height, px(50.));
    assert_eq!(target("receipt-read-0").label, "alice");
    click(cx, "receipt-unread-0");
    assert_eq!(target("card-action").label, "发消息");
    cx.update(|_, cx| assert_eq!(view.read(cx).card.account, "bob"));
}

#[gpui::test]
fn offline_and_stranger_alerts_are_scoped_to_the_active_session(cx: &mut TestAppContext) {
    use store::events::{Effect, Event};
    let (view, cx) = shell(cx);
    assert_eq!(target("safety-tip").bounds.size.height, px(36.));
    let chat = p2p_conversation_id("me", "charlie");
    cx.update(|_, cx| {
        view.update(cx, |a, cx| {
            let snapshot = sdk::ContactsSnapshot {
                rows: a.store.directory.rows().to_vec(),
                ..Default::default()
            };
            let serial = a.store.directory.begin_refresh();
            a.store.directory.apply_snapshot(serial, snapshot);
            a.store.conversations.upsert(ConversationRow {
                id: chat.clone(),
                title: "访客".into(),
                updated_at: 25,
                ..Default::default()
            });
            a.select_conversation(chat.clone(), cx);
            a.store.apply(Event::Connection(Box::new(
                nim::LoginDetailEvent::Disconnected(None),
            )));
            cx.notify()
        })
    });
    cx.run_until_parked();
    assert!(target("network-alert").label.contains("不可用"));
    click(cx, "stranger-close");
    assert!(
        !ui::targets::snapshot()
            .iter()
            .any(|t| t.key == "stranger-close")
    );
    click(cx, "conversation-1");
    click(cx, "conversation-0");
    assert!(target("stranger-close").enabled);
    let state = |s| Event::Connection(Box::new(nim::LoginDetailEvent::ConnectStatus(s)));
    cx.update(|_, cx| {
        view.update(cx, |a, cx| {
            a.store.directory.upsert(ContactRow {
                id: "charlie".into(),
                kind: "好友".into(),
                ..Default::default()
            });
            a.store.apply(state(nim::ConnectStatus::Connecting));
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert!(
        !ui::targets::snapshot()
            .iter()
            .any(|t| t.key == "stranger-close")
    );
    assert!(target("network-alert").label.contains("重连"));
    cx.update(|_, cx| {
        view.update(cx, |a, cx| {
            assert!(matches!(
                a.store.apply(state(nim::ConnectStatus::Connected)),
                Effect::Reconnected
            ));
            assert!(matches!(
                a.store.apply(state(nim::ConnectStatus::Connected)),
                Effect::Render
            ));
            cx.notify()
        })
    });
    cx.run_until_parked();
    assert!(target("safety-tip").label.contains("体验"));
    click(cx, "message-composer");
    cx.simulate_input("草稿");
    cx.update(|_, cx| {
        view.update(cx, |a, cx| {
            assert!(matches!(
                a.store
                    .apply(Event::Login(Box::new(nim::LoginEvent::KickedOffline(
                        Default::default()
                    )))),
                Effect::KickedOffline
            ));
            a.handle_kicked_offline(cx);
        })
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        let a = view.read(cx);
        assert_eq!(a.page, Page::Login);
        assert!(a.store.messages.draft().is_empty() && a.store.account().is_empty());
        assert!(!a.auto_login_pending);
        assert!(a.login_error.contains("踢下线"));
    });
}

#[gpui::test]
fn search_modal_filters_contacts_and_opens_the_right_target(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "conversation-0");
    click(cx, "message-composer");
    cx.simulate_input("草稿甲");
    cx.update(|_, cx| {
        view.update(cx, |a, cx| {
            a.store.directory.set_blocked("bob".into(), true);
            a.store.directory.set_alias("alice", "Alice 备注".into());
            let row = ContactRow::from_team(&nim::Team {
                team_id: "100".into(),
                name: "测试讨论组".into(),
                server_extension: Some(r#"{"im_ui_kit_group":true}"#.into()),
                ..Default::default()
            });
            a.store.conversations.upsert(ConversationRow {
                id: row.conversation_id("me"),
                title: row.title.clone(),
                ..Default::default()
            });
            a.store.directory.upsert(row);
            cx.notify();
        })
    });
    cx.run_until_parked();
    click(cx, "search-input");
    assert_eq!(
        target("global-search-panel").bounds.size,
        size(px(800.), px(450.))
    );
    assert_eq!(target("global-search-panel").bounds.top(), px(100.));
    assert_eq!(target("directory-result-0").bounds.size.height, px(50.));
    assert_eq!(target("directory-result-1").label, "测试讨论组");
    cx.simulate_input("bob");
    assert!(
        ui::targets::snapshot()
            .iter()
            .all(|t| !t.key.starts_with("directory-result-"))
    );
    click(cx, "clear-search");
    cx.simulate_input("备注");
    assert_eq!(target("directory-result-0").label, "Alice 备注");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(view.read(cx).store.messages.draft(), "草稿甲"));
    click(cx, "nav-contacts");
    click(cx, "search-input");
    cx.simulate_input("讨论");
    click(cx, "directory-result-0");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.page, Page::Conversations);
        assert_eq!(app.store.messages.selected(), Some("me|2|100"));
        assert!(app.search.is_empty() && !app.search_open);
    });
    click(cx, "chat-settings");
    assert_eq!(target("settings-mute").label, "讨论组免打扰");
    assert!(ui::targets::snapshot().iter().all(|t| !matches!(
        t.key.as_str(),
        "team-nick" | "team-management" | "settings-pin" | "team-transfer"
    )));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    click(cx, "search-input");
    cx.simulate_input("alice");
    click(cx, "directory-result-0");
    cx.update(|_, cx| assert_eq!(view.read(cx).store.messages.draft(), "草稿甲"));
}

#[gpui::test]
fn resizable_column_and_discussion_picker_follow_desktop_geometry(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    assert_eq!(target("conversation-0").bounds.size.width, px(250.));
    assert_eq!(target("conversation-splitter").bounds.size.width, px(3.));
    let start = target("conversation-splitter").bounds.center();
    cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
    cx.run_until_parked();
    for delta in [200., -30., 12.] {
        cx.simulate_mouse_move(
            start + gpui::point(px(delta), px(0.)),
            Some(MouseButton::Left),
            Default::default(),
        );
        cx.run_until_parked();
        assert_eq!(
            target("conversation-0").bounds.size.width,
            px((250.0_f32 + delta).clamp(240., 400.))
        );
    }
    cx.simulate_mouse_up(start, MouseButton::Left, Default::default());
    cx.run_until_parked();
    cx.update(|_, cx| assert!(view.read(cx).resize_origin.is_none()));
    click(cx, "header-add-button");
    click(cx, "add-menu-discussion");
    assert!(
        !ui::targets::snapshot()
            .iter()
            .any(|t| t.key == "create-team-name-input" || t.key == "team-avatar-0")
    );
    cx.simulate_input("bob");
    click(cx, "pick-member-0");
    assert!(target("confirm-create-team").enabled);
    cx.update(|_, cx| assert_eq!(view.read(cx).proposed_team_name(), "me、bob"));
    click(cx, "cancel-create-team");
    click(cx, "header-add-button");
    click(cx, "add-menu-team");
    assert!(target("create-team-name-input").enabled);
    assert!(!target("confirm-create-team").enabled);
}

#[gpui::test]
fn window_close_is_modal_and_cancel_restores_the_editor(cx: &mut TestAppContext) {
    use store::ClosePreference::*;
    let (view, cx) = shell(cx);
    cx.update(|window, cx| ImKitApp::observe_close(window, &view, cx));
    click(cx, "conversation-0");
    click(cx, "message-composer");
    cx.simulate_input("草稿");
    assert!(!cx.simulate_close());
    cx.run_until_parked();
    let dialog = target("window-close-dialog").bounds;
    assert_eq!(dialog.size, size(px(460.), px(270.)));
    assert!(
        ui::targets::snapshot()
            .iter()
            .all(|t| t.key != "message-composer")
    );
    click(cx, "choose-minimize");
    click(cx, "remember-close");
    assert!(!cx.simulate_close());
    cx.simulate_click(gpui::point(px(18.), px(40.)), Default::default());
    cx.run_until_parked();
    click(cx, "cancel-close");
    cx.simulate_input("继续");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.desktop.close_preference, Ask);
        assert_eq!(app.store.messages.draft(), "草稿继续");
    });
    cx.simulate_keystrokes("cmd-w");
    cx.run_until_parked();
    click(cx, "remember-close");
    cx.simulate_keystrokes("escape");
    cx.update(|_, cx| assert!(view.read(cx).close_ui.prompt.is_none()));
    assert!(!cx.simulate_close());
    cx.run_until_parked();
    click(cx, "remember-close");
    click(cx, "confirm-close");
    cx.update(|_, cx| assert_eq!(view.read(cx).desktop.close_preference, Quit));
    assert!(cx.simulate_close());
}

#[gpui::test]
fn window_close_preference_dropdown_and_minimize(cx: &mut TestAppContext) {
    use store::ClosePreference::*;
    let (view, cx) = shell(cx);
    cx.update(|window, cx| ImKitApp::observe_close(window, &view, cx));
    click(cx, "sidebar-settings");
    click(cx, "settings-open");
    let panel = target("settings-modal-panel").bounds;
    assert_eq!(panel.size, size(px(550.), px(500.)));
    assert_eq!(panel.origin.y, px(100.));
    click(cx, "close-select");
    cx.simulate_keystrokes("down escape");
    assert!(
        ui::targets::snapshot()
            .iter()
            .all(|t| t.key != "close-quit")
    );
    click(cx, "close-select");
    click(cx, "close-quit");
    cx.update(|_, cx| assert_eq!(view.read(cx).desktop.close_preference, Quit));
    click(cx, "close-select");
    cx.simulate_keystrokes("down enter");
    cx.update(|_, cx| assert_eq!(view.read(cx).desktop.close_preference, Ask));
    click(cx, "confirm-settings");
    assert!(!cx.simulate_close());
    cx.run_until_parked();
    cx.simulate_keystrokes("up space enter");
    cx.update(|_, cx| assert_eq!(view.read(cx).desktop.close_preference, Minimize));
    assert!(!cx.simulate_close());
    cx.update(|_, cx| {
        assert!(view.read(cx).close_ui.prompt.is_none());
        view.update(cx, |app, cx| app.logout(cx));
    });
    assert!(cx.simulate_close());
}

#[gpui::test]
fn language_switch_keeps_user_content_and_localizes_login(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "conversation-0");
    click(cx, "message-composer");
    cx.simulate_input("发送");
    click(cx, "sidebar-settings");
    click(cx, "settings-language");
    cx.simulate_keystrokes("escape");
    assert!(target("settings-language").enabled);
    click(cx, "settings-language");
    click(cx, "language-en");
    assert_eq!(target("send").label, "Send");
    assert_eq!(target("search-input").label, "Search");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.store.messages.draft(), "发送");
        assert_eq!(
            app.text_inputs["message-composer"].read(cx).placeholder(),
            "Send to alice"
        );
        assert_eq!(
            app.text_inputs["contact-search-input"]
                .read(cx)
                .placeholder(),
            "Search contacts"
        );
    });
    click(cx, "sidebar-settings");
    assert_eq!(target("settings-language").label, "English");
    click(cx, "settings-open");
    assert_eq!(target("close-select").label, "Ask every time");
    assert_eq!(
        target("setting-notification").label,
        "Desktop Notifications"
    );
    click(cx, "confirm-settings");
    click(cx, "nav-contacts");
    assert_eq!(target("friends").label, "My Friends");
    click(cx, "friends");
    click(cx, "contact-0");
    click(cx, "open-friend-chat");
    cx.update(|_, cx| assert_eq!(view.read(cx).store.messages.draft(), "发送"));
    click(cx, "sidebar-settings");
    click(cx, "settings-language");
    click(cx, "language-zh");
    assert_eq!(target("send").label, "发送");
    click(cx, "sidebar-settings");
    click(cx, "settings-language");
    click(cx, "language-en");
    cx.update(|_, cx| view.update(cx, |app, cx| app.logout(cx)));
    cx.run_until_parked();
    assert_eq!(target("login").label, "Log in");
    assert_eq!(target("login-account").label, "Account");
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).text_inputs["login-account"]
                .read(cx)
                .placeholder(),
            "Enter account"
        )
    });
    ui::i18n::set(store::Language::Chinese);
}

#[gpui::test]
fn composer_pastes_images_and_text_without_sending_or_stealing_focus(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "conversation-0");
    click(cx, "message-composer");
    let image = Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../assets/electron/logo.png").to_vec(),
    );
    cx.update(|_, cx| {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("/tmp/仅作文本.png".into()))
    });
    cx.simulate_keystrokes("cmd-v");
    cx.run_until_parked();
    cx.update(|_, cx| {
        let messages = &view.read(cx).store.messages;
        assert_eq!(messages.draft(), "/tmp/仅作文本.png");
        assert!(messages.picked_filename().is_none());
        cx.write_to_clipboard(gpui::ClipboardItem::new_image(&image));
    });
    cx.simulate_keystrokes("cmd-v");
    cx.run_until_parked();
    assert!(target("pending-file").label.ends_with(".png"));
    let path = cx.update(|window, cx| {
        let app = view.read(cx);
        assert!(
            app.text_inputs["message-composer"]
                .read(cx)
                .focus_handle()
                .is_focused(window)
        );
        assert_eq!(app.store.messages.draft(), "/tmp/仅作文本.png");
        assert!(app.store.messages.rows().is_empty());
        app.store.messages.picked_image().unwrap().to_path_buf()
    });
    assert!(path.is_file());
    cx.simulate_keystrokes("cmd-z");
    cx.update(|_, cx| assert!(view.read(cx).store.messages.draft().is_empty()));
    assert!(path.is_file());
    cx.simulate_keystrokes("cmd-shift-z");
    click(cx, "conversation-1");
    cx.update(|_, cx| assert!(view.read(cx).store.messages.picked_filename().is_none()));
    click(cx, "conversation-0");
    click(cx, "remove-file");
    assert!(!path.exists());
    // Switching conversations deliberately resets the editor undo history.
    click(cx, "message-composer");
    cx.simulate_keystrokes("cmd-z");
    cx.update(|_, cx| assert_eq!(view.read(cx).store.messages.draft(), "/tmp/仅作文本.png"));
    click(cx, "search-input");
    cx.simulate_keystrokes("cmd-v");
    cx.run_until_parked();
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.search.is_empty() && app.store.messages.picked_filename().is_none());
    });
}

#[gpui::test]
fn attachment_drop_validates_limits_and_preserves_existing_draft(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "conversation-0");
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("a b.txt");
    std::fs::write(&file, b"ok").unwrap();
    let large = temp.path().join("large.bin");
    std::fs::File::create(&large)
        .unwrap()
        .set_len(100 * 1024 * 1024 + 1)
        .unwrap();
    for path in [file.clone(), large] {
        cx.update(|_, cx| view.update(cx, |app, cx| app.stage_path(path, None, cx)));
        cx.run_until_parked();
        assert_eq!(target("pending-file").label, "a b.txt");
    }
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).toast.as_ref().unwrap().text,
            "文件/视频大小最大支持100Mb"
        );
    });
    click(cx, "remove-file");
    assert!(file.is_file());
}

#[gpui::test]
fn textarea_measures_wrapped_rows_and_clamps_at_four(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "conversation-0");
    click(cx, "message-composer");
    let height = || target("message-composer").bounds.size.height;
    assert_eq!(height(), px(36.));
    cx.simulate_input("甲");
    cx.simulate_keystrokes("shift-enter");
    cx.run_until_parked();
    assert_eq!(height(), px(56.));
    cx.simulate_input("乙\n丙\n丁\n戊");
    cx.run_until_parked();
    assert_eq!(height(), px(96.));
    cx.simulate_keystrokes("up home");
    cx.simulate_input("标记");
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).store.messages.draft(),
            "甲\n乙\n丙\n标记丁\n戊"
        )
    });
    cx.simulate_keystrokes("cmd-a backspace");
    cx.run_until_parked();
    assert_eq!(height(), px(36.));
    cx.simulate_input(&"很长的一句话".repeat(90));
    cx.run_until_parked();
    assert_eq!(height(), px(96.));
    click(cx, "conversation-1");
    assert_eq!(height(), px(36.));
}

#[gpui::test]
fn sms_login_and_welcome_validate_without_sending(cx: &mut TestAppContext) {
    cx.update(ui::text_input::bind_keys);
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut app = ImKitApp::new(cx);
        app.fixed_login_mode = false;
        app.login_welcome = true;
        app.login_mode = LoginMode::Sms;
        app.sms_api_base_url = "http://127.0.0.1:0".into();
        app.set_text_input_value("login-app-key", "unit-test", cx);
        app.set_text_input_value("login-mobile", "", cx);
        app
    });
    // TestPlatform only dispatches on_blur for its active virtual window.
    cx.update(|window, _| window.activate_window());
    cx.simulate_resize(size(px(1000.), px(720.)));
    cx.run_until_parked();
    assert_eq!(target("login-welcome").bounds.size.height, px(50.));
    click(cx, "login-welcome");
    assert_eq!(target("login-mode-sms").label, "验证码登录");
    assert!(!target("login").enabled && !target("send-sms-code").enabled);
    click(cx, "login-mobile");
    cx.simulate_input("15400000000");
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    cx.update(|w, cx| {
        let app = view.read(cx);
        assert_eq!(app.mobile, "15400000000");
        assert!(
            app.text_inputs["login-sms-code"]
                .read(cx)
                .focus_handle()
                .is_focused(w),
            "tab failed"
        );
        assert!(app.mobile_blurred, "blur missing");
        assert!(app.invalid_login_field(LoginField::Mobile));
    });
    assert_eq!(target("mobile-invalid").label, "请输入正确的手机号");
    click(cx, "login-mobile");
    cx.update(|_, cx| {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
            " 138-0000-0000 extra 99".into(),
        ))
    });
    cx.simulate_keystrokes("cmd-a cmd-v tab");
    cx.simulate_input("0A12345678");
    cx.run_until_parked();
    assert!(target("login").enabled && target("send-sms-code").enabled);
    assert_eq!(target("login").bounds.size.height, px(50.));
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            assert_eq!(app.mobile, "13800000000");
            assert_eq!(app.sms_code, "01234567");
            app.sms.sent(std::time::Instant::now());
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert!(!target("send-sms-code").enabled);
    click(cx, "login-mode-token");
    assert!(target("login-account").enabled);
    click(cx, "toggle-token-visibility");
    cx.update(|_, cx| {
        assert!(
            !view.read(cx).text_inputs["login-token"]
                .read(cx)
                .is_masked()
        )
    });
    click(cx, "login-mode-sms");
    assert!(!target("send-sms-code").enabled);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            assert!(app.text_inputs["login-token"].read(cx).is_masked());
            assert!(!app.show_token);
            app.sms_api_base_url.clear();
            assert!(!app.can_submit_login());
            cx.notify();
        });
    });
    cx.run_until_parked();
    assert!(!target("login").enabled);
    click(cx, "login-mobile");
    cx.simulate_keystrokes("tab enter");
    cx.update(|_, cx| assert!(view.read(cx).login_error.is_empty()));
    click(cx, "clear-login-sms-code");
    assert!(!target("login").enabled);
}

#[gpui::test]
fn desktop_about_menu_is_modal_and_restores_editor_focus(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    cx.update(|window, cx| ImKitApp::bind_desktop_menu(window.window_handle(), cx));
    cx.dispatch_action(about::ShowWindow);
    click(cx, "conversation-0");
    click(cx, "message-composer");
    cx.simulate_input("保存草稿");
    cx.dispatch_action(about::ShowAbout);
    cx.run_until_parked();
    assert_eq!(target("about-panel").bounds.size.width, px(600.));
    assert_eq!(target("about-version").label, env!("CARGO_PKG_VERSION"));
    assert!(target("about-website").enabled && target("about-contact").enabled);
    assert!(
        ui::targets::snapshot()
            .iter()
            .all(|t| t.key != "message-composer")
    );
    cx.simulate_keystrokes("tab escape");
    cx.run_until_parked();
    cx.update(|window, cx| {
        let app = view.read(cx);
        assert!(app.about.is_none());
        assert!(
            app.text_inputs["message-composer"]
                .read(cx)
                .focus_handle()
                .is_focused(window)
        );
        assert_eq!(app.store.messages.draft(), "保存草稿");
    });
    cx.dispatch_action(about::ShowAbout);
    cx.run_until_parked();
    click(cx, "about-close");
    assert!(target("message-composer").enabled);
    cx.update(|_, cx| view.update(cx, |app, cx| app.logout(cx)));
    cx.run_until_parked();
    cx.simulate_resize(size(px(520.), px(450.)));
    cx.dispatch_action(about::ShowAbout);
    cx.run_until_parked();
    let bounds = target("about-panel").bounds;
    assert!(bounds.size.height <= px(405.) && bounds.size.width <= px(468.));
    cx.simulate_click(gpui::point(px(4.), px(4.)), Default::default());
    cx.run_until_parked();
    assert!(target("login-account").enabled);
}

mod performance;

#[gpui::test]
fn reply_recall_call_menu_and_team_receipts(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    let chat = model::team_conversation_id("me", "group");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.store
                .directory
                .upsert(ContactRow::from_team(&nim::Team {
                    team_id: "group".into(),
                    name: "群聊".into(),
                    owner_account_id: "me".into(),
                    ..Default::default()
                }));
            app.store.directory.set_alias("alice", "本地备注".into());
            app.select_conversation(chat.clone(), cx);
            let messages = &mut app.store.messages;
            let rev = messages.begin_roster();
            messages.set_roster(
                &chat,
                rev,
                vec![nim::TeamMember {
                    account_id: "alice".into(),
                    team_id: "group".into(),
                    team_nick: Some("小爱".into()),
                    ..Default::default()
                }],
            );
            messages.apply_messages(
                (0..3)
                    .map(|i| Message {
                        conversation_id: chat.clone(),
                        conversation_type: nim::ConversationType::Team,
                        message_client_id: i.to_string(),
                        create_time: i + 100,
                        sender_id: if i == 1 { "me" } else { "alice" }.into(),
                        is_self: i == 1,
                        message_type: if i == 2 {
                            nim::MessageType::Call
                        } else {
                            nim::MessageType::Text
                        },
                        text: format!("消息{i}"),
                        sending_state: Some(nim::MessageSendingState::Succeeded),
                        ..Default::default()
                    })
                    .collect(),
            );
            messages.update_team_receipt(nim::TeamMessageReadReceipt {
                conversation_id: chat.clone(),
                message_client_id: "1".into(),
                read_count: 1,
                unread_count: 1,
                ..Default::default()
            });
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert!(target("message-receipt-1").enabled);
    right_click(cx, "bubble-0");
    click(cx, "msg-reply");
    cx.update(|_, cx| assert_eq!(view.read(cx).store.messages.draft(), "@小爱 "));
    cx.simulate_keystrokes("end backspace backspace");
    cx.update(|_, cx| assert_eq!(view.read(cx).store.messages.draft(), "@小"));
    cx.simulate_keystrokes("cmd-a backspace");
    click(cx, "cancel-reply");
    right_click(cx, "bubble-2");
    assert!(target("msg-multi").enabled && target("msg-delete").enabled);
    assert!(
        !ui::targets::snapshot()
            .iter()
            .any(|t| matches!(t.key.as_str(), "msg-reply" | "msg-forward" | "msg-favorite"))
    );
    cx.simulate_keystrokes("escape");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let m = &mut app.store.messages;
            m.update_team_receipt(nim::TeamMessageReadReceipt {
                conversation_id: chat.clone(),
                message_client_id: "1".into(),
                read_count: 2,
                unread_count: 0,
                ..Default::default()
            });
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert!(!target("message-receipt-1").enabled);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.store.messages.mark_message_recalled(&chat, "1");
            app.store.messages.mark_message_recalled(&chat, "0");
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert!(!ui::targets::snapshot().iter().any(|t| t.key == "reedit-0"));
    click(cx, "reedit-1");
    cx.update(|_, cx| assert_eq!(view.read(cx).store.messages.draft(), "消息1"));
}

#[gpui::test]
fn joined_team_lookup_and_invite_picker(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    let id = model::team_conversation_id("me", "12345");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.store
                .directory
                .upsert(ContactRow::from_team(&nim::Team {
                    team_id: "12345".into(),
                    name: "用例群".into(),
                    owner_account_id: "me".into(),
                    ..Default::default()
                }));
            app.store.conversations.upsert(ConversationRow {
                id: id.clone(),
                title: "用例群".into(),
                ..Default::default()
            });
            cx.notify();
        })
    });
    cx.run_until_parked();
    click(cx, "header-add-button");
    click(cx, "add-menu-join");
    click(cx, "join-team-id-input");
    cx.simulate_input("12345");
    assert_eq!(target("confirm-join-team").label, "查找");
    click(cx, "confirm-join-team");
    assert_eq!(target("confirm-join-team").label, "去聊天");
    click(cx, "confirm-join-team");
    cx.update(|_, cx| assert_eq!(view.read(cx).store.messages.selected(), Some(id.as_str())));
    click(cx, "chat-settings");
    click(cx, "team-info");
    click(cx, "team-avatar-4");
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).team_avatar.as_deref(),
            Some(contacts::TEAM_AVATARS[4])
        )
    });
    click(cx, "team-name");
    cx.simulate_keystrokes("cmd-a backspace");
    click(cx, "save-team-info");
    cx.update(|_, cx| assert!(view.read(cx).status.contains("群名称不能为空")));
    click(cx, "settings-back");
    click(cx, "add-chat-member");
    assert!(!target("picker-confirm").enabled);
    click(cx, "member-action-0");
    click(cx, "member-action-1");
    assert!(target("picker-confirm").enabled);
    click(cx, "member-remove-0");
    cx.update(|_, cx| assert_eq!(view.read(cx).team_selection, ["bob"]));
    click(cx, "picker-cancel");
}

#[gpui::test]
fn verification_descriptions_and_confirmation_text(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    cx.update(|_, cx| {
        view.update(cx, |app, _| {
            let d = &mut app.store.directory;
            for (name, joined) in [("aaa", 1), ("zzz", 2)] {
                d.upsert(ContactRow::from_team(&nim::Team {
                    team_id: name.into(),
                    name: format!("群{name}"),
                    team_member_time: Some(joined),
                    ..Default::default()
                }));
            }
            assert_eq!(d.filtered(ContactSection::Groups, "")[0].id, "zzz");
            let friend = nim::FriendAddApplication {
                applicant_account_id: "new".into(),
                recipient_account_id: "me".into(),
                ..Default::default()
            };
            d.record_friend_request(friend, "me");
            assert_eq!(
                ui::i18n::contact_subtitle(&d.filtered(ContactSection::Requests, "")[0]),
                "new 添加您为好友"
            );
            for (kind, verb, n) in [
                (nim::TeamJoinActionType::Invitation, "邀请您加入群聊", 1),
                (nim::TeamJoinActionType::Application, "申请加入群聊", 2),
            ] {
                d.record_team_request(nim::TeamJoinActionInfo {
                    team_id: "aaa".into(),
                    action_type: kind,
                    operator_account_id: "bob".into(),
                    timestamp: n,
                    ..Default::default()
                });
                let desc = ui::i18n::contact_subtitle(&d.filtered(ContactSection::Requests, "")[0]);
                assert_eq!(desc, format!("bob {verb} 群aaa"));
            }
            assert_eq!(d.pending_count("me"), 3);
            d.select(Some("aaa".into()));
            for (action, copy) in [
                (
                    ConfirmAction::LeaveTeam("aaa".into()),
                    ("提醒", "是否确认退出该群聊？"),
                ),
                (
                    ConfirmAction::ChangeTeam("aaa".into(), TeamAction::Dismiss),
                    ("提醒", "是否确认解散该群聊？"),
                ),
                (
                    ConfirmAction::ChangeTeam("aaa".into(), TeamAction::Kick("bob".into())),
                    ("提醒", "是否确认移出该群成员？"),
                ),
                (ConfirmAction::Logout, ("退出登录", "你确认要退出登录？")),
                (
                    ConfirmAction::DeleteFriend("bob".into()),
                    ("删除好友", "确认删除该好友？"),
                ),
            ] {
                app.confirm_action = Some(action);
                assert_eq!(app.confirm_copy(), copy);
            }
            app.store
                .directory
                .upsert(ContactRow::from_team(&nim::Team {
                    team_id: "aaa".into(),
                    is_discussion: true,
                    ..Default::default()
                }));
            app.confirm_action = Some(ConfirmAction::LeaveTeam("aaa".into()));
            assert_eq!(app.confirm_copy(), ("提醒", "是否确认退出该讨论组？"));
            app.confirm_action = None;
        })
    });
}
#[gpui::test]
fn empty_search_and_clearing_input_drop_previous_query(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "conversation-0");
    click(cx, "chat-history");
    cx.simulate_input("关键词");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let m = &mut app.store.messages;
            let query = m.begin_search("关键词", false).unwrap();
            m.finish_search(query, Ok((Vec::new(), String::new())));
            assert_eq!(m.search_status(), Some("暂无搜索结果"));
            cx.notify();
        })
    });
    cx.simulate_keystrokes("cmd-a backspace");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.message_search.is_empty());
        assert!(app.store.messages.search_status().is_none());
        assert!(app.store.messages.search_keyword().is_empty());
    });
}

#[gpui::test]
fn delete_dispatch_does_not_wait_for_a_second_confirmation(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "conversation-0");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let id = app.store.messages.selected().unwrap().to_owned();
            app.store.messages.apply_messages(
                (0..2)
                    .map(|i| Message {
                        conversation_id: id.clone(),
                        message_client_id: format!("virtual-{i}"),
                        sender_id: if i == 0 { "alice" } else { "me" }.into(),
                        is_self: i == 1,
                        text: "演示".into(),
                        message_type: nim::MessageType::Text,
                        create_time: 1 + i,
                        ..Default::default()
                    })
                    .collect(),
            );
            cx.notify();
        })
    });
    cx.run_until_parked();
    right_click(cx, "bubble-1");
    click(cx, "msg-revoke");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.toast.as_ref().unwrap().text, "已超过时间无法撤回");
        assert!(
            app.confirm_action.is_none() && !app.store.messages.get("virtual-1").unwrap().recalled
        );
    });
    for i in [1, 0] {
        right_click(cx, &format!("bubble-{i}"));
        click(cx, "msg-delete");
        cx.update(|_, cx| assert!(view.read(cx).confirm_action.is_none()));
    }
}

#[gpui::test]
fn opening_verification_clears_only_unread_counts(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            for (i, person, read) in [(1, "a", false), (2, "a", false), (3, "b", true)] {
                app.store.directory.record_friend_request(
                    nim::FriendAddApplication {
                        server_id: i.to_string(),
                        timestamp: i,
                        applicant_account_id: person.into(),
                        recipient_account_id: "me".into(),
                        read,
                        ..Default::default()
                    },
                    "me",
                );
            }
            app.store
                .directory
                .record_team_request(nim::TeamJoinActionInfo {
                    team_id: "g".into(),
                    operator_account_id: "c".into(),
                    ..Default::default()
                });
            cx.notify();
        })
    });
    click(cx, "nav-contacts");
    assert_eq!(target("verification-unread").label, "2");
    click(cx, "valid-msg");
    assert!(
        !ui::targets::snapshot()
            .iter()
            .any(|t| t.key == "verification-unread")
    );
    cx.update(|_, cx| {
        let dir = &view.read(cx).store.directory;
        assert_eq!(dir.pending_count("me"), 3);
        assert_eq!(dir.unread_requests("me"), 0);
        assert_eq!(dir.filtered(ContactSection::Requests, "").len(), 3);
    });
}

#[gpui::test]
fn quoted_message_jump_and_failed_message_controls(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    let chat = model::team_conversation_id("me", "group");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.select_conversation(chat.clone(), cx);
            let messages = &mut app.store.messages;
            let rev = messages.begin_roster();
            messages.set_roster(
                &chat,
                rev,
                vec![nim::TeamMember {
                    account_id: "alice".into(),
                    team_id: "group".into(),
                    team_nick: Some("群昵称".into()),
                    ..Default::default()
                }],
            );
            for i in 0..3 {
                let mut msg = Message {
                    message_client_id: i.to_string(),
                    sender_id: if i == 0 { "alice" } else { "me" }.into(),
                    conversation_id: chat.clone(),
                    conversation_type: nim::ConversationType::Team,
                    is_self: i != 0,
                    text: format!("消息{i}"),
                    message_type: nim::MessageType::Text,
                    create_time: i + 1,
                    sending_state: Some(if i == 0 {
                        nim::MessageSendingState::Succeeded
                    } else {
                        nim::MessageSendingState::Failed
                    }),
                    thread_reply: (i == 1).then(|| nim::MessageRefer {
                        conversation_id: chat.clone(),
                        message_client_id: "0".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                msg.message_status.error_code = match i {
                    1 => 102426,
                    2 => 195002,
                    _ => 0,
                };
                messages.apply_messages(vec![msg]);
            }
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert_eq!(target("quote-1").label, "群昵称：消息0");
    assert!(target("retry-message-1").enabled);
    assert!(!target("retry-message-2").enabled);
    assert_eq!(target("retry-message-2").label, "触发敏感词");
    click(cx, "quote-1");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            assert_eq!(app.highlighted.as_deref(), Some("0"));
            app.store.directory.set_alias("alice", "新备注".into());
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert_eq!(target("quote-1").label, "新备注：消息0");
    right_click(cx, "bubble-1");
    assert!(target("msg-delete").enabled);
    assert!(!ui::targets::snapshot().iter().any(|t| matches!(
        t.key.as_str(),
        "msg-revoke" | "msg-edit" | "msg-forward" | "msg-reply"
    )));
    cx.simulate_keystrokes("escape");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.store.messages.mark_message_recalled(&chat, "0");
            app.store.messages.set_draft("我的草稿".into());
            app.sync_composer(cx);
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert!(!target("quote-1").enabled);
    click(cx, "retry-message-1");
    cx.update(|_, cx| {
        view.update(cx, |app, _| {
            assert_eq!(app.store.messages.draft(), "我的草稿");
            assert!(!app.store.messages.retry_pending("1"));
        })
    });
}

mod team_verification;
