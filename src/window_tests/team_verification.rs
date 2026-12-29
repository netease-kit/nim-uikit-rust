//! Phase-driven SDK checks. Reuse one isolated data directory per participant
//! so the local join-action database survives logout and offline delivery.
use super::*;
use nim::{Client, TeamAgreeMode, TeamJoinMode, TeamType};
use std::{env, time::Instant};

struct Logout;
impl Drop for Logout {
    fn drop(&mut self) {
        sdk::logout();
    }
}

fn wait_for(
    cx: &mut VisualTestContext,
    view: &Entity<ImKitApp>,
    stage: &str,
    ready: impl Fn(&ImKitApp) -> bool,
) {
    let start = Instant::now();
    loop {
        cx.run_until_parked();
        if cx.update(|_, cx| ready(view.read(cx))) {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(16),
            "timeout at {stage}"
        );
        std::thread::sleep(Duration::from_millis(60));
    }
    println!("VERIFY {stage}");
}

fn cloud_team(id: &str) -> nim::Team {
    smol::block_on(async {
        Client::team_service()
            .unwrap()
            .get_team_info_from_cloud(id, TeamType::Normal)
            .await
            .unwrap()
    })
}

fn permissions(team: &nim::Team) -> [bool; 4] {
    let ext: serde_json::Value = team
        .server_extension
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();
    [
        team.update_info_mode == nim::TeamUpdateInfoMode::All,
        team.invite_mode == nim::TeamInviteMode::All,
        ext["yxAllowAt"] != "manager",
        ext["yxAllowTop"] != "manager",
    ]
}

#[test]
#[ignore = "requires dedicated accounts and an explicit team verification phase"]
fn native_approval() {
    assert_eq!(env::var("NIM_NATIVE_TEST").as_deref(), Ok("1"));
    let ids: [String; 3] = env::var("NIM_TEST_ACCOUNTS")
        .unwrap()
        .split(',')
        .map(str::to_owned)
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    let me = env::var("NIM_ACCOUNT").unwrap();
    let step = env::var("NIM_TEST_APPROVAL_STEP").unwrap();
    let run = env::var("NIM_TEST_RUN").unwrap();
    assert!(
        ids.contains(&me)
            && ids.iter().all(|id| !id.is_empty())
            && ids.iter().collect::<std::collections::HashSet<_>>().len() == 3
    );
    assert!(run.len() >= 8 && run.chars().all(|c| c.is_ascii_alphanumeric()));
    assert!(env::var_os("NIM_DATA_DIR").is_some() && sdk::data_dir().ends_with(&me));
    let name = format!("Rune 验证 {run}");
    let config =
        sdk::load_saved_login(&PathBuf::from(env::var_os("NIM_TEST_PROFILE_DIR").unwrap()))
            .unwrap();
    let mut ctx = TestAppContext::single();
    ctx.update(ui::text_input::bind_keys);
    let (view, cx) = ctx.add_window_view(|_, cx| {
        let mut app = ImKitApp::new(cx);
        app.remember_login = false;
        app.fixed_login_mode = true;
        app.set_text_input_value("login-app-key", config.app_key, cx);
        app.set_text_input_value("login-account", &me, cx);
        app.set_text_input_value("login-token", config.token, cx);
        app
    });
    let _logout = Logout;
    cx.simulate_resize(size(px(1280.), px(840.)));
    click(cx, "login");
    let ready = |cx: &mut VisualTestContext, stage: &str, check: &dyn Fn(&ImKitApp) -> bool| {
        wait_for(cx, &view, stage, check)
    };
    ready(cx, "login", &|app| {
        app.store.account() == me
            && ids
                .iter()
                .all(|i| i == &me || app.store.directory.friend(i).is_some())
    });
    let owner = me == ids[0];
    let id = if step == "create" {
        assert!(owner && env::var_os("NIM_TEST_GROUP").is_none());
        let groups = smol::block_on(
            Client::team_service()
                .unwrap()
                .get_joined_team_list(&[TeamType::Normal]),
        )
        .unwrap();
        assert!(
            groups.iter().all(|g| g.name != name),
            "fixture already exists"
        );
        let created =
            smol::block_on(sdk::create_team(name.clone(), None, &ids[1..2], false)).unwrap();
        println!("FIXTURE created, read the group ID in the owner’s team list");
        assert!(created.failed_list.is_empty());
        created.team.team_id
    } else {
        env::var("NIM_TEST_GROUP").unwrap()
    };
    let team = cloud_team(&id);
    assert!(
        team.team_id == id
            && team.name == name
            && team.owner_account_id == ids[0]
            && !team.is_discussion
    );
    println!(
        "VERIFY cloud join={:?} consent={:?} count={} valid={} effective={}",
        team.join_mode,
        team.agree_mode,
        team.member_count,
        team.is_valid_team,
        team.is_team_effective
    );
    println!(
        "VERIFY default policies {:?} extension_empty={}",
        permissions(&team),
        team.server_extension
            .as_deref()
            .unwrap_or_default()
            .is_empty()
    );
    if owner {
        let members = smol::block_on(sdk::group_members(&id, TeamType::Normal)).unwrap();
        assert!(
            members.iter().all(|m| ids.contains(&m.account_id))
                && members.iter().any(|m| m.account_id == ids[0])
        );
        println!(
            "VERIFY roster={} applicant={}",
            members.len(),
            members.iter().any(|m| m.account_id == ids[2])
        );
    }
    let run = Verification {
        view,
        me,
        ids,
        team,
        id,
        name,
        step: step.clone(),
        owner,
    };
    match step.as_str() {
        "create" => {
            assert_eq!(run.team.join_mode, TeamJoinMode::Free);
            assert_eq!(run.team.agree_mode, TeamAgreeMode::NoAuth);
            println!("VERIFY defaults");
        }
        "promote" | "demote" | "promote-guest" | "restrict" | "allow" | "member" | "manager"
        | "watch-demotion" | "invite" | "leave" | "enable" | "disable" | "disable-approval"
        | "disable-consent" => run.settings(cx),
        "invalid" => run.invalid(cx),
        "apply" | "wait-approval" | "free" | "open" => run.lookup(cx),
        "approve" | "deny" | "join" | "decline" | "observe" => run.respond(cx),
        "rejection" => run.rejection(cx),
        "verify-left" => run.verify_left(cx),
        "notices" => run.notices(cx),
        "restore" => run.restore(),
        _ => panic!("unknown phase"),
    }
}

struct Verification {
    view: Entity<ImKitApp>,
    me: String,
    ids: [String; 3],
    team: nim::Team,
    id: String,
    name: String,
    step: String,
    owner: bool,
}
impl Verification {
    fn wait(&self, cx: &mut VisualTestContext, stage: &str, check: &dyn Fn(&ImKitApp) -> bool) {
        wait_for(cx, &self.view, stage, check);
    }
    fn check_role(&self, cx: &mut VisualTestContext) {
        let manager = self.step != "member";
        if self.me == self.ids[2] {
            cx.update(|_, cx| {
                let d = &self.view.read(cx).store.directory;
                let sorted: Vec<_> = d.members().iter().map(|m| m.account_id.as_str()).collect();
                assert_eq!(
                    sorted,
                    if manager {
                        [&self.ids[0], &self.ids[2], &self.ids[1]]
                    } else {
                        [&self.ids[0], &self.ids[1], &self.ids[2]]
                    }
                );
                println!("VERIFY member order owner first, guest_manager={manager}");
            });
        }
        let has = |key: &str| {
            ui::targets::snapshot()
                .iter()
                .any(|t| t.key == key && t.enabled)
        };
        cx.update(|_, cx| {
            let t = self.view.read(cx).store.directory.selected_team().unwrap();
            assert_eq!(t.join_mode, self.team.join_mode);
            assert_eq!(t.agree_mode, self.team.agree_mode);
        });
        let rights = permissions(&self.team);
        let edit = manager || rights[0];
        let invite = manager || rights[1];
        assert_eq!(has("team-management"), manager);
        assert!(!has("team-transfer"));
        assert_eq!(has("add-chat-member"), invite);
        click(cx, "team-info");
        assert_eq!(has("save-team-info"), edit);
        click(cx, "settings-back");
        cx.update(|_, cx| {
            assert_eq!(
                self.view.read(cx).store.allow_mention_all(),
                manager || rights[2]
            )
        });
        if manager {
            click(cx, "team-management");
            assert!(!has("edit-managers"));
            assert!(has("team-consent") && has("team-approval"));
            if self.step == "watch-demotion" {
                self.wait(cx, "no further management access", &|app| {
                    !app.store.team_access(&self.team).manager
                });
                assert!(!has("team-approval") && !has("team-management") && has("team-info"));
                cx.update(|_, cx| {
                    assert!(
                        self.view
                            .read(cx)
                            .store
                            .team_request(&self.id, TeamAction::RequireApproval(true))
                            .is_none()
                    )
                });
            }
        }
        println!("VERIFY role manager={manager} edit={edit} invite={invite} rights={rights:?}");
    }
    fn invite(&self, cx: &mut VisualTestContext) {
        assert!(
            self.owner
                && self.team.agree_mode == TeamAgreeMode::Auth
                && self.team.member_count == 2
        );
        click(cx, "add-chat-member");
        let idx = cx.update(|_, cx| {
            self.view
                .read(cx)
                .store
                .directory
                .rows()
                .iter()
                .position(|r| r.kind == "好友" && r.id == self.ids[2])
                .unwrap()
        });
        click(cx, &format!("member-action-{idx}"));
        cx.update(|_, cx| assert_eq!(self.view.read(cx).team_selection, self.ids[2..]));
        click(cx, "picker-confirm");
        self.wait(cx, "invitation submitted", &|app| {
            !app.team_busy && app.status == "邀请已发送"
        });
    }
    fn leave(&self, cx: &mut VisualTestContext) {
        assert_eq!(target("team-exit").label, "退出群聊");
        click(cx, "team-exit");
        cx.update(|_,cx|assert!(matches!(&self.view.read(cx).confirm_action,Some(ConfirmAction::LeaveTeam(key)) if key==&self.id)));
        click(cx, "confirm-ok");
        self.wait(cx, "left group", &|app| {
            app.status == "已退出群组" && app.joined_team(&self.id).is_none()
        });
        let chat = model::team_conversation_id(&self.me, &self.id);
        cx.update(|_, cx| {
            let app = self.view.read(cx);
            println!(
                "VERIFY after exit selected={} conversation={} settings={}",
                app.store.messages.selected() == Some(chat.as_str()),
                app.store.conversations.get(&chat).is_some(),
                app.chat_settings.is_some()
            );
        });
        assert!(!cloud_team(&self.id).is_valid_team);
        let mode = cx.update(|_, cx| self.view.read(cx).store.conversations.mode());
        self.wait(cx, "conversation removed locally and in SDK", &|app| {
            app.store.messages.selected() != Some(chat.as_str())
                && app.store.conversations.get(&chat).is_none()
                && app.chat_settings.is_none()
                && smol::block_on(mode.snapshot())
                    .unwrap()
                    .iter()
                    .all(|r| r.id != chat)
        });
    }
    fn change_role(&self, cx: &mut VisualTestContext) {
        assert!(self.owner);
        let on = self.step != "demote";
        let target = if self.step == "promote-guest" {
            &self.ids[2]
        } else {
            &self.ids[1]
        };
        click(cx, "edit-managers");
        let index = cx.update(|_, cx| {
            let app = self.view.read(cx);
            assert!(app.initial_managers.iter().all(|x| x == target));
            assert_ne!(app.initial_managers.contains(target), on);
            app.store
                .directory
                .members()
                .iter()
                .position(|m| m.account_id == *target)
                .unwrap()
        });
        click(cx, &format!("member-action-{index}"));
        cx.update(|_, cx| {
            assert_eq!(
                self.view.read(cx).team_selection,
                if on {
                    std::slice::from_ref(target)
                } else {
                    &[]
                }
            )
        });
        click(cx, "picker-confirm");
        let role = if on {
            nim::TeamMemberRole::Manager
        } else {
            nim::TeamMemberRole::Normal
        };
        self.wait(cx, "role updated", &|app| {
            !app.team_busy
                && app
                    .store
                    .directory
                    .members()
                    .iter()
                    .any(|m| m.account_id == *target && m.member_role == Some(role))
        });
        assert!(
            smol::block_on(sdk::group_members(&self.id, TeamType::Normal))
                .unwrap()
                .iter()
                .any(|m| m.account_id == *target && m.member_role == Some(role))
        );
    }
    fn permissions(&self, cx: &mut VisualTestContext) {
        let on = self.step == "allow";
        let before = permissions(&self.team);
        println!("VERIFY initial rights={before:?}");
        for (index, key) in [
            "team-allow-edit",
            "team-allow-invite",
            "team-allow-at",
            "team-allow-top",
        ]
        .into_iter()
        .enumerate()
        {
            if before[index] == on {
                continue;
            }
            click(cx, key);
            click(
                cx,
                if on {
                    "permission-all"
                } else {
                    "permission-manager"
                },
            );
            self.wait(cx, key, &|app| {
                !app.team_busy
                    && app
                        .store
                        .directory
                        .selected_team()
                        .is_some_and(|t| permissions(t)[index] == on)
            });
            assert_eq!(permissions(&cloud_team(&self.id))[index], on);
        }
        assert_eq!(permissions(&cloud_team(&self.id)), [on; 4]);
        println!("VERIFY permissions persisted all={on}");
    }
    fn settings(&self, cx: &mut VisualTestContext) {
        if self.step == "leave" {
            assert!(
                self.me == self.ids[2]
                    && self.team.is_valid_team
                    && self.team.owner_account_id != self.me
            );
        } else if self.step == "member" || self.step == "manager" || self.step == "watch-demotion" {
            assert!(self.me == self.ids[1] || self.me == self.ids[2]);
        } else {
            assert!(self.owner || self.me == self.ids[1]);
        }

        click(cx, "nav-contacts");
        click(cx, "groups");
        let key = ui::targets::snapshot()
            .into_iter()
            .find(|t| t.key.starts_with("contact-") && t.label == self.name)
            .unwrap()
            .key;
        click(cx, &key);
        self.wait(cx, "team roster", &|app| {
            app.store.directory.selected() == Some(&self.id)
                && app.store.directory.members().len() >= 2
        });
        click(cx, "open-team-chat");
        click(cx, "chat-settings");
        self.wait(cx, "settings", &|app| {
            app.store.directory.selected() == Some(&self.id)
                && app.store.directory.members().len() >= 2
        });
        if matches!(self.step.as_str(), "member" | "manager" | "watch-demotion") {
            return self.check_role(cx);
        }
        if self.step == "invite" {
            return self.invite(cx);
        }
        if self.step == "leave" {
            return self.leave(cx);
        }
        click(cx, "team-management");
        if matches!(self.step.as_str(), "promote" | "demote" | "promote-guest") {
            return self.change_role(cx);
        }
        if matches!(self.step.as_str(), "restrict" | "allow") {
            return self.permissions(cx);
        }
        let change_join = self.step != "disable-consent";
        let change_consent = self.step != "disable-approval";
        let enable = self.step == "enable";
        for (key, needed, enabled) in [
            (
                "team-approval",
                change_join,
                self.team.join_mode == TeamJoinMode::Apply,
            ),
            (
                "team-consent",
                change_consent,
                self.team.agree_mode == TeamAgreeMode::Auth,
            ),
        ] {
            if !needed || enabled == enable {
                continue;
            }
            assert!(target(key).enabled);
            click(cx, key);
            self.wait(cx, key, &|app| {
                !app.team_busy
                    && app.store.directory.selected_team().is_some_and(|t| {
                        if key == "team-approval" {
                            (t.join_mode == TeamJoinMode::Apply) == enable
                        } else {
                            (t.agree_mode == TeamAgreeMode::Auth) == enable
                        }
                    })
            });
        }
        let t = cloud_team(&self.id);
        if change_join {
            assert_eq!(t.join_mode == TeamJoinMode::Apply, enable);
        }
        if change_consent {
            assert_eq!(t.agree_mode == TeamAgreeMode::Auth, enable);
        }
        println!(
            "VERIFY permissions saved join={:?} consent={:?}",
            t.join_mode, t.agree_mode
        );
    }
    fn invalid(&self, cx: &mut VisualTestContext) {
        click(cx, "header-add-button");
        click(cx, "add-menu-join");
        click(cx, "join-team-id-input");
        cx.simulate_input("0");
        click(cx, "confirm-join-team");
        self.wait(cx, "invalid number", &|app| !app.store.team_lookup.busy());
        cx.update(|_, cx| {
            let lookup = &self.view.read(cx).store.team_lookup;
            assert!(lookup.result().is_none());
            assert_eq!(lookup.error(), "暂无搜索结果");
        });
        assert_eq!(target("confirm-join-team").label, "查找");
    }
    fn lookup(&self, cx: &mut VisualTestContext) {
        assert_eq!(self.me, self.ids[2]);
        click(cx, "header-add-button");
        click(cx, "add-menu-join");
        click(cx, "join-team-id-input");
        cx.simulate_input(&self.id);
        click(cx, "confirm-join-team");
        self.wait(cx, "lookup complete", &|app| !app.store.team_lookup.busy());
        cx.update(|_, cx| {
            assert!(
                self.view
                    .read(cx)
                    .store
                    .team_lookup
                    .result()
                    .is_some_and(|r| r.id == self.id && r.title == self.name)
            )
        });
        if self.step != "open" {
            assert!(!self.team.is_valid_team);
            assert_eq!(
                self.team.join_mode,
                if self.step == "free" {
                    TeamJoinMode::Free
                } else {
                    TeamJoinMode::Apply
                }
            );
            assert_eq!(target("confirm-join-team").label, "添加");
            click(cx, "confirm-join-team");
            self.wait(cx, "apply complete", &|app| !app.store.team_lookup.busy());
            cx.update(|_, cx| {
                let app = self.view.read(cx);
                println!(
                    "VERIFY submit pending={} joined={} error={}",
                    app.status == "入群申请已发送",
                    app.joined_team(&self.id).is_some(),
                    app.status.contains("失败")
                );
                if self.step != "free" {
                    assert!(app.status == "入群申请已发送" && app.joined_team(&self.id).is_none());
                } else {
                    assert!(app.joined_team(&self.id).is_some());
                }
            });
        }
        if self.step != "apply" {
            let chat = model::team_conversation_id(&self.me, &self.id);
            self.wait(cx, "joined team in directory", &|app| {
                app.joined_team(&self.id).is_some()
            });
            assert_eq!(target("confirm-join-team").label, "去聊天");
            click(cx, "confirm-join-team");
            self.wait(cx, "joined team chat", &|app| {
                app.store.messages.selected() == Some(&chat) && !app.join_team_modal_open
            });
            assert!(cloud_team(&self.id).is_valid_team);
        }
    }
    fn respond(&self, cx: &mut VisualTestContext) {
        use nim::TeamJoinActionType as Kind;
        let invitation = matches!(self.step.as_str(), "join" | "decline");
        let accept = matches!(self.step.as_str(), "join" | "approve");
        assert!(if invitation {
            self.me == self.ids[2]
        } else {
            self.me == self.ids[0] || self.me == self.ids[1]
        });
        let action = if invitation {
            Kind::Invitation
        } else {
            Kind::Application
        };
        let sender = if invitation {
            &self.ids[0]
        } else {
            &self.ids[2]
        };
        let matches = |r: &&nim::TeamJoinActionInfo| {
            r.team_id == self.id
                && r.action_type == action
                && r.operator_account_id == *sender
                && model::incoming_team_request(r, &self.me)
        };
        self.wait(cx, "incoming request", &|app| {
            app.store
                .directory
                .team_requests()
                .iter()
                .any(|r| matches(&r))
        });
        let request = cx.update(|_, cx| {
            self.view
                .read(cx)
                .store
                .directory
                .team_requests()
                .iter()
                .find(matches)
                .unwrap()
                .clone()
        });
        let key = model::team_request_key(&request);
        let unread =
            cx.update(|_, cx| self.view.read(cx).store.directory.unread_requests(&self.me));
        println!(
            "VERIFY incoming type={action:?} unread={unread} read={} note={}",
            request.read,
            request.postscript.is_some()
        );
        if self.step == "observe" {
            return;
        }
        assert!(
            cx.update(|_, cx| {
                let d = &self.view.read(cx).store.directory;
                d.friend_requests().iter().all(|r| {
                    r.read
                        || r.recipient_account_id != self.me
                        || r.status != nim::FriendAddApplicationStatus::Init
                }) && d.team_requests().iter().all(|r| {
                    r.read || !model::incoming_team_delivery(r, &self.me) || r.team_id == self.id
                })
            }),
            "unrelated unread requests"
        );
        click(cx, "nav-contacts");
        click(cx, "valid-msg");
        self.wait(cx, "verification team title", &|app| {
            app.store
                .directory
                .rows()
                .iter()
                .any(|r| r.id == key && r.title == self.name)
        });
        let (idx, has_name) = cx.update(|_, cx| {
            let d = &self.view.read(cx).store.directory;
            let rows = d.filtered(ContactSection::Requests, "");
            let i = rows.iter().position(|r| r.id == key).unwrap();
            (i, rows[i].title == self.name)
        });
        println!("VERIFY display group_name={has_name}");
        click(cx, &format!("contact-{idx}"));
        cx.update(|_, cx| {
            let app = self.view.read(cx);
            assert_eq!(app.store.directory.selected(), Some(key.as_str()));
            let active = app.store.directory.team_request(&self.me).unwrap();
            assert!(
                active.team_id == self.id
                    && active.operator_account_id == *sender
                    && active.timestamp == request.timestamp
                    && active.action_type == action
            );
        });
        self.wait(cx, "mark request read", &|app| {
            app.store
                .directory
                .team_requests()
                .iter()
                .any(|r| model::team_request_key(r) == key && r.read)
        });
        self.wait(cx, "unread badge cleared", &|app| {
            app.store.directory.unread_requests(&self.me) == 0
        });
        assert!(target("accept-team-request").enabled && target("reject-team-request").enabled);
        click(
            cx,
            if accept {
                "accept-team-request"
            } else {
                "reject-team-request"
            },
        );
        self.wait(cx, "response finished", &|app| {
            app.status == "已同意"
                || app.status == "已拒绝"
                || app.status.starts_with("处理申请失败")
        });
        let status = if accept { "已同意" } else { "已拒绝" };
        cx.update(|_, cx| {
            let app = self.view.read(cx);
            assert!(app.status == status, "request failed");
            assert!(
                app.store
                    .directory
                    .rows()
                    .iter()
                    .any(|r| r.id == key && r.request_status == Some(status))
            );
            assert!(app.store.directory.team_request(&self.me).is_none());
        });
        println!("VERIFY resolved accept={accept} actionable=false");
        if invitation {
            if accept {
                self.wait(cx, "accepted invitation in directory", &|app| {
                    app.joined_team(&self.id).is_some()
                });
            }
            assert_eq!(cloud_team(&self.id).is_valid_team, accept);
        }
        if self.owner {
            let members = smol::block_on(sdk::group_members(&self.id, TeamType::Normal)).unwrap();
            assert_eq!(members.iter().any(|m| m.account_id == self.ids[2]), accept);
            println!("VERIFY after response applicant={accept}");
        }
    }
    fn rejection(&self, cx: &mut VisualTestContext) {
        use nim::TeamJoinActionType as Kind;
        let kind = if self.owner {
            Kind::RejectInvitation
        } else {
            assert_eq!(self.me, self.ids[2]);
            Kind::RejectApplication
        };
        let actor = if self.owner {
            &self.ids[2]
        } else {
            &self.ids[0]
        };
        self.wait(cx, "rejection notification", &|app| {
            app.store.directory.team_requests().iter().any(|r| {
                r.team_id == self.id && r.action_type == kind && r.operator_account_id == *actor
            })
        });
        cx.update(|_, cx| {
            let d = &self.view.read(cx).store.directory;
            assert!(d.friend_requests().iter().all(|r| r.read
                || r.recipient_account_id != self.me
                || r.status != nim::FriendAddApplicationStatus::Init));
            assert!(d.team_requests().iter().all(|r| r.read
                || !model::incoming_team_delivery(r, &self.me)
                || r.team_id == self.id));
            println!(
                "VERIFY result unread={} pending={}",
                d.unread_requests(&self.me),
                d.pending_count(&self.me)
            );
        });
        click(cx, "nav-contacts");
        click(cx, "valid-msg");
        self.wait(cx, "notice read with group name", &|app| {
            let d = &app.store.directory;
            d.team_requests()
                .iter()
                .any(|r| r.team_id == self.id && r.action_type == kind && r.read)
                && d.rows().iter().any(|r| {
                    r.team_action == Some(kind)
                        && r.title == self.name
                        && r.request_status == Some("已拒绝")
                })
        });
        let idx = cx.update(|_, cx| {
            let d = &self.view.read(cx).store.directory;
            let rows = d.filtered(ContactSection::Requests, "");
            let i = rows
                .iter()
                .position(|r| r.team_action == Some(kind) && r.title == self.name)
                .unwrap();
            let text = ui::i18n::contact_subtitle(&rows[i]);
            assert!(text.contains(actor) && text.contains("拒绝") && text.contains(&self.name));
            i
        });
        click(cx, &format!("contact-{idx}"));
        assert!(
            !ui::targets::snapshot()
                .iter()
                .any(|r| r.key == "accept-team-request" || r.key == "reject-team-request")
        );
        println!("VERIFY rejection is informational");
    }
    fn verify_left(&self, cx: &mut VisualTestContext) {
        let chat = model::team_conversation_id(&self.me, &self.id);
        assert_eq!(self.me, self.ids[2]);
        assert!(!self.team.is_valid_team);
        cx.update(|_, cx| {
            let app = self.view.read(cx);
            assert!(
                app.joined_team(&self.id).is_none() && app.store.conversations.get(&chat).is_none()
            );
            assert!(
                smol::block_on(app.store.conversations.mode().snapshot())
                    .unwrap()
                    .iter()
                    .all(|r| r.id != chat),
                "exit notice persisted"
            );
        });
        println!("VERIFY still absent after login");
    }
    fn notices(&self, cx: &mut VisualTestContext) {
        assert!(self.owner || self.me == self.ids[1]);
        let chat = model::team_conversation_id(&self.me, &self.id);
        let history = smol::block_on(store::MessageStore::history(chat.clone())).unwrap();
        let notices: Vec<_> = history
            .iter()
            .filter(|m| {
                m.message_type == nim::MessageType::Notification && m.conversation_id == chat
            })
            .map(model::ChatMessage::from_sdk)
            .collect();
        let descriptions = cx.update(|_, cx| {
            notices
                .iter()
                .filter_map(|m| self.view.read(cx).team_notice(m))
                .collect::<Vec<_>>()
        });
        println!(
            "VERIFY notices={} formatted={}",
            notices.len(),
            descriptions.len()
        );
        assert_eq!(descriptions.len(), notices.len());
        for label in [
            "开启了入群审核",
            "关闭了入群审核",
            "开启了入群邀请需要同意",
            "关闭了入群邀请需要同意",
            "群资料修改权限",
            "邀请他人权限",
            "@所有人权限",
            "置顶消息权限",
            "被任命为管理员",
            "被移除管理员",
            "加入群组",
            "离开了群组",
        ] {
            println!(
                "VERIFY notice {label} count={}",
                descriptions.iter().filter(|s| s.contains(label)).count()
            );
        }
        assert!(descriptions.iter().any(|s| s.contains("入群审核")));
        assert!(descriptions.iter().any(|s| s.contains("入群邀请需要同意")));
    }
    fn restore(&self) {
        assert!(
            self.owner
                && self.team.join_mode == TeamJoinMode::Free
                && self.team.agree_mode == TeamAgreeMode::NoAuth
                && self.team.member_count == 2
        );
        let members = smol::block_on(sdk::group_members(&self.id, TeamType::Normal)).unwrap();
        assert!(
            members.iter().any(|m| m.account_id == self.ids[1]
                && m.member_role == Some(nim::TeamMemberRole::Normal))
        );
        // Only clear extension keys added by this run to a fresh fixture.
        if let Some(raw) = self
            .team
            .server_extension
            .as_deref()
            .filter(|s| !s.is_empty())
        {
            let ext: serde_json::Map<String, serde_json::Value> =
                serde_json::from_str(raw).unwrap();
            assert!(
                ext.keys()
                    .all(|k| matches!(k.as_str(), "lastOpt" | "yxAllowAt" | "yxAllowTop"))
            );
        }
        let params = nim::UpdateTeamInfoParams {
            invite_mode: Some(nim::TeamInviteMode::Manager),
            update_info_mode: Some(nim::TeamUpdateInfoMode::Manager),
            server_extension: Some(String::new()),
            ..Default::default()
        };
        smol::block_on(Client::team_service().unwrap().update_team_info(
            &self.id,
            TeamType::Normal,
            &params,
            &Default::default(),
        ))
        .unwrap();
        let t = cloud_team(&self.id);
        assert_eq!(permissions(&t), [false, false, true, true]);
        assert!(t.server_extension.as_deref().unwrap_or_default().is_empty());
        println!("VERIFY original roster, roles, extension and permissions restored");
    }
}
#[gpui::test]
fn lookup_cards_reset_on_input_and_handle_invite_only_teams(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    click(cx, "header-add-button");
    click(cx, "add-menu-join");
    assert!(!target("confirm-join-team").enabled);
    click(cx, "join-team-id-input");
    cx.simulate_input("12345");
    let found = |cx: &mut VisualTestContext, mode: nim::TeamJoinMode| {
        cx.update(|_, cx| {
            view.update(cx, |app, cx| {
                let id = &app.join_team_id;
                let lookup = &mut app.store.team_lookup;
                let token = lookup.search(id, "").unwrap();
                lookup.found_team(
                    token,
                    id,
                    Ok(nim::Team {
                        team_id: id.clone(),
                        name: "非成员群".into(),
                        is_valid_team: false,
                        join_mode: mode,
                        ..Default::default()
                    }),
                );
                cx.notify();
            })
        });
        cx.run_until_parked();
    };
    found(cx, nim::TeamJoinMode::Private);
    let action = target("confirm-join-team");
    assert_eq!(action.label, "仅限邀请");
    assert!(!action.enabled);
    assert!(
        !ui::targets::snapshot()
            .iter()
            .any(|t| t.key == "cancel-join-team")
    );
    cx.simulate_keystrokes("enter");
    cx.update(|_, cx| assert!(!view.read(cx).store.team_lookup.busy()));
    cx.simulate_input("6");
    assert_eq!(target("confirm-join-team").label, "查找");
    found(cx, nim::TeamJoinMode::Apply);
    assert_eq!(target("confirm-join-team").label, "添加");
    assert!(target("confirm-join-team").enabled);
    click(cx, "close-contact-dialog");
    cx.update(|_, cx| assert!(view.read(cx).store.team_lookup.result().is_none()));
}

#[gpui::test]
fn team_decisions_can_be_read_but_never_approved_again(cx: &mut TestAppContext) {
    use nim::TeamJoinActionType::*;
    let (view, cx) = shell(cx);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let d = &mut app.store.directory;
            for kind in [
                RejectApplication,
                RejectInvitation,
                AcceptApplication,
                AcceptInvitation,
            ] {
                d.record_team_request(nim::TeamJoinActionInfo {
                    team_id: "100".into(),
                    operator_account_id: "alice".into(),
                    from_account_id: "me".into(),
                    target_account_id: "alice".into(),
                    action_type: kind,
                    ..Default::default()
                });
            }
            assert_eq!(d.pending_count("me"), 0);
            assert_eq!(d.unread_requests("me"), 4);
            let requests = d.begin_request_names();
            assert_eq!(requests.len(), 1);
            assert_eq!(requests[0].1, ["100"]);
            assert!(d.begin_request_names().is_empty());
            d.finish_request_names(
                &requests[0].1,
                vec![nim::Team {
                    team_id: "100".into(),
                    name: "测试群".into(),
                    is_valid_team: false,
                    ..Default::default()
                }],
            );
            assert!(d.filtered(ContactSection::Groups, "").is_empty());
            let notices = d.filtered(ContactSection::Requests, "");
            assert_eq!(notices.len(), 4);
            for row in notices {
                let text = ui::i18n::contact_subtitle(&row);
                assert!(text.contains("alice") && text.contains("测试群"));
                assert!(row.request_status.is_some());
                d.select(Some(row.id));
                assert!(d.team_request("me").is_none());
            }
            cx.notify();
        })
    });
    click(cx, "nav-contacts");
    click(cx, "valid-msg");
    click(cx, "contact-0");
    assert!(ui::targets::snapshot().iter().all(|t| !matches!(
        t.key.as_str(),
        "accept-team-request" | "reject-team-request"
    )));
    cx.update(|_, cx| assert_eq!(view.read(cx).store.directory.unread_requests("me"), 0));
}

#[gpui::test]
fn changing_manager_visibility_relabels_the_same_history_row(cx: &mut TestAppContext) {
    let (view, cx) = shell(cx);
    let chat = model::team_conversation_id("me", "100");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.store
                .directory
                .upsert(ContactRow::from_team(&nim::Team {
                    team_id: "100".into(),
                    name: "测试群".into(),
                    owner_account_id: "alice".into(),
                    ..Default::default()
                }));
            app.store.conversations.upsert(ConversationRow {
                id: chat.clone(),
                title: "测试群".into(),
                ..Default::default()
            });
            app.select_conversation(chat.clone(), cx);
            app.store.messages.apply_messages(vec![Message {
                conversation_id: chat.clone(),
                conversation_type: nim::ConversationType::Team,
                message_client_id: "update".into(),
                sender_id: "alice".into(),
                message_type: nim::MessageType::Notification,
                attachment: Some(nim::MessageAttachment::TeamNotification(Box::new(
                    nim::MessageTeamNotificationAttachment {
                        r#type: nim::MessageNotificationType::TeamUpdateTinfo,
                        updated_team_info: Some(nim::UpdatedTeamInfo {
                            invite_mode: Some(nim::TeamInviteMode::Manager),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }]);
            cx.notify();
        });
    });
    for enabled in [true, false, true] {
        cx.update(|_, cx| {
            view.update(cx, |app, cx| {
                app.store.settings.preferences.team_managers = enabled;
                cx.notify();
            })
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let app = view.read(cx);
            let row = app.store.messages.get("update").unwrap();
            let notice = app.team_notice(row).unwrap();
            assert!(
                notice.contains("alice")
                    && notice.contains("邀请他人权限")
                    && notice.contains("群主")
            );
            assert_eq!(notice.contains("管理员"), enabled);
            assert!(!row.selectable());
        });
    }
}
