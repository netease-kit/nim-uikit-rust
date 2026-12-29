//! Explicitly opted-in checks for a dedicated test account and a three-person test team.
//! Read back from the cloud, restore the modified fields, then assert results.
use super::*;

async fn profile(me: &str) -> Option<store::Profile> {
    let user = Client::user_service()
        .ok()?
        .get_user_list_from_cloud(&[me.to_owned()])
        .await
        .ok()?
        .into_iter()
        .find(|u| u.account_id == me)?;
    let mut settings = store::SettingsStore::default();
    settings.update_user(user);
    Some(settings.profile().clone())
}

async fn cloud_team(id: &str) -> Option<nim::Team> {
    Client::team_service()
        .ok()?
        .get_team_info_from_cloud(id, TeamType::Normal)
        .await
        .ok()
        .filter(|t| t.team_id == id)
}

async fn pause() {
    smol::Timer::after(Duration::from_millis(600)).await;
}

async fn check_profile(me: &str) -> bool {
    let before = profile(me).await.expect("cloud profile unavailable");
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("avatar.png");
    image::RgbImage::from_fn(96, 96, |x, y| image::Rgb([x as u8 * 2, 96, y as u8 * 2]))
        .save(&path)
        .unwrap();
    let mut desired = before.clone();
    desired.name = "Rune 验收".into();
    desired.sign = "自动化验收 🙂".into();
    let saved = desired.clone().save(before.clone(), Some(path)).await;
    pause().await;
    let actual = profile(me).await;
    let mut uri = None;
    let hit = if let (Ok(new), Some(current)) = (&saved, &actual) {
        uri = new.avatar.clone();
        current == new
            && new.name == desired.name
            && new.sign == desired.sign
            && new.avatar != before.avatar
            && new.avatar.as_ref().is_some_and(|s| !s.is_empty())
    } else {
        false
    };
    let matched = uri
        .as_deref()
        .and_then(|url| sdk::download_nos(url, 1024 * 1024).ok())
        .and_then(|data| image::load_from_memory(&data).ok())
        .is_some_and(|img| img.width() == 96 && img.height() == 96);
    println!(
        "ROUNDTRIP profile saved={} cloud_match={hit} avatar_decoded={matched}",
        saved.is_ok()
    );
    // Restore only the fields changed by this test. The SDK clears an unset avatar via "".
    let service = Client::user_service().unwrap();
    let mut restored = false;
    for _ in 0..3 {
        if let Some(p) = profile(me).await {
            if p.name == before.name
                && p.sign == before.sign
                && p.avatar.as_deref().unwrap_or_default()
                    == before.avatar.as_deref().unwrap_or_default()
            {
                restored = true;
                break;
            }
            let ours = p.name == desired.name
                && p.sign == desired.sign
                && (p.avatar == uri || p.avatar == before.avatar);
            if !ours {
                break;
            }
            let _ = service
                .update_self_user_profile(&nim::UserUpdateParams {
                    name: Some(before.name.clone()),
                    sign: Some(before.sign.clone()),
                    avatar: Some(before.avatar.clone().unwrap_or_default()),
                    ..Default::default()
                })
                .await;
        }
        pause().await;
    }
    println!("ROUNDTRIP profile restored={restored}");
    assert!(
        restored,
        "check the dedicated account before further changes"
    );
    hit && matched
}

async fn check_team(team: nim::Team) -> bool {
    let id = team.team_id.clone();
    let proposed = "   ";
    let saved = ContactStore::save_team(
        team.clone(),
        proposed.into(),
        team.intro.clone().unwrap_or_default(),
        team.announcement.clone().unwrap_or_default(),
        None,
    )
    .await;
    pause().await;
    let mut restored = false;
    let mut hit = false;
    for _ in 0..4 {
        if let Some(current) = cloud_team(&id).await {
            if current.name == team.name {
                restored = true;
                break;
            }
            if !current.name.trim().is_empty() {
                break;
            }
            hit = current.name == proposed;
            let _ = Client::team_service()
                .unwrap()
                .update_team_info(
                    &id,
                    TeamType::Normal,
                    &nim::UpdateTeamInfoParams {
                        name: Some(team.name.clone()),
                        ..Default::default()
                    },
                    &Default::default(),
                )
                .await;
        }
        pause().await;
    }
    println!(
        "ROUNDTRIP whitespace saved={} cloud_match={hit} restored={restored}",
        saved.is_ok()
    );
    assert!(
        restored,
        "check the dedicated group name before further changes"
    );
    saved.is_ok() && hit
}

struct TestTeam {
    ids: [String; 3],
    me: String,
    team: nim::Team,
    _data: tempfile::TempDir,
}

impl Drop for TestTeam {
    fn drop(&mut self) {
        sdk::logout();
    }
}

async fn isolated_team() -> TestTeam {
    assert_eq!(env::var("NIM_NATIVE_TEST").as_deref(), Ok("1"));
    let ids: [String; 3] = env::var("NIM_TEST_ACCOUNTS")
        .unwrap()
        .split(',')
        .map(str::to_owned)
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    let me = env::var("NIM_ACCOUNT").unwrap();
    assert!(ids.contains(&me) && !me.is_empty());
    let run = env::var("NIM_TEST_RUN").unwrap();
    let group = env::var("NIM_TEST_GROUP").unwrap();
    assert!(!run.is_empty() && !group.is_empty());
    let config =
        sdk::load_saved_login(&PathBuf::from(env::var_os("NIM_TEST_PROFILE_DIR").unwrap()))
            .unwrap();
    let temp = tempfile::tempdir().unwrap();

    sdk::login(
        config.app_key,
        me.clone(),
        config.token,
        temp.path().to_owned(),
    )
    .await
    .unwrap();
    smol::Timer::after(Duration::from_secs(2)).await;
    let team = cloud_team(&group).await.expect("test team unavailable");
    let members = sdk::group_members(&group, TeamType::Normal).await.unwrap();
    assert!(
        team.name == format!("Rune 联调 {run}")
            && team.owner_account_id == ids[0]
            && members.len() == ids.len()
            && ids
                .iter()
                .all(|id| members.iter().any(|m| m.account_id == *id))
    );
    println!("ROUNDTRIP verified isolated team");

    TestTeam {
        ids,
        me,
        team,
        _data: temp,
    }
}

#[test]
#[ignore = "temporarily edits and restores the designated test account and isolated team"]
fn temporary_profile_and_team() {
    assert_eq!(env::var("NIM_NATIVE_TEST").as_deref(), Ok("1"));
    assert_eq!(env::var("NIM_TEST_ROUNDTRIP").as_deref(), Ok("1"));
    smol::block_on(async {
        let test = isolated_team().await;
        assert_eq!(test.ids[0], test.me);
        let profile_ok = check_profile(&test.me).await;
        let team_ok = check_team(test.team.clone()).await;
        assert!(profile_ok && team_ok);
    });
}

#[test]
#[ignore = "sends a text and a retried quoted reply to the designated test team"]
fn retry_group_reply() {
    let marker = env::var("NIM_TEST_RETRY").expect("unique retry test marker");
    assert!(marker.len() >= 6 && marker.chars().all(|c| c.is_ascii_alphanumeric()));
    smol::block_on(async {
        let test = isolated_team().await;
        let owner = &test.ids[0];
        let peer = &test.ids[1];
        let group = &test.team.team_id;
        let chat = model::team_conversation_id(&test.me, group);
        let subject = format!("Rune 引用定位 {marker}");
        let reply = format!("@{peer} 🙂 回复重发 {marker}");
        let mut store = store::MessageStore::default();
        store.select(chat.clone());
        if &test.me == owner && env::var("NIM_TEST_SEND_RETRY").as_deref() == Ok("1") {
            let service = Client::message_service().unwrap();
            let parent = service
                .send_message(
                    &Message::text(&subject).unwrap(),
                    &chat,
                    &Default::default(),
                    None,
                )
                .await
                .unwrap()
                .message;
            let mut failed = Message::text(&reply).unwrap();
            let id = failed.message_client_id.clone();
            assert!(!id.is_empty());
            failed.sender_id = owner.clone();
            failed.receiver_id = group.clone();
            failed.conversation_id = chat.clone();
            failed.conversation_type = nim::ConversationType::Team;
            failed.is_self = true;
            failed.sending_state = Some(nim::MessageSendingState::Failed);
            failed.message_status.error_code = 408;
            failed.thread_reply = Some(nim::MessageRefer {
                conversation_id: chat.clone(),
                conversation_type: parent.conversation_type,
                sender_id: owner.clone(),
                receiver_id: group.clone(),
                message_client_id: parent.message_client_id.clone(),
                message_server_id: parent.message_server_id.clone(),
                create_time: parent.create_time,
            });
            let token = format!("@{peer}");
            failed.server_extension=Some(serde_json::json!({"yxAitMsg":{(peer):{"text":token,"segments":[{"start":0,"end":token.encode_utf16().count(),"broken":false}]}}}).to_string());
            failed.push_config.force_push = true;
            failed.push_config.force_push_content = reply.clone();
            failed.push_config.force_push_account_ids = vec![peer.clone()];
            // Keep only the failed row. The SDK must resolve the missing parent.
            store.apply_messages(vec![failed]);
            store.set_draft("下一条草稿".into());
            let request = store.prepare_resend(&id).unwrap();
            let sent = request.execute(None).await.unwrap();
            let same = sent.message_client_id == id;
            assert!(store.finish_send(request, Some(sent)));
            println!(
                "ROUNDTRIP retry same_id={same} draft={} rows={}",
                store.draft() == "下一条草稿",
                store.rows().len()
            );
            assert!(same && store.draft() == "下一条草稿" && store.rows().len() == 1);
        }
        let parent = receive(&chat, owner, &subject).await.unwrap();
        let received = receive(&chat, owner, &reply).await.unwrap();
        let refer = received.thread_reply.as_ref().expect("missing reference");
        let valid_id = refer.message_client_id == parent.message_client_id;
        let own_chat = refer.conversation_id == chat;
        let mentioned = store::mentions(&received)
            .iter()
            .any(|m| m.account == *peer);
        let mut check = store::MessageStore::default();
        check.select(chat.clone());
        check.apply_messages(vec![parent, received.clone()]);
        let available = check.reference_available(refer);
        println!(
            "ROUNDTRIP retry parent={valid_id} own_chat={own_chat} mentioned={mentioned} available={available}"
        );
        assert!(valid_id && mentioned && available);
        assert!(
            store::MessageStore::resolve_reference(refer)
                .await
                .unwrap()
                .is_some_and(|m| m.text == subject)
        );
        println!("ROUNDTRIP retry lookup=true");
    });
}

impl TestTeam {
    async fn snapshot(&self) -> Option<store::RootStore> {
        let id = &self.team.team_id;
        let members = sdk::group_members(id, TeamType::Normal).await.ok()?;
        if members.len() != 3
            || !self
                .ids
                .iter()
                .all(|uid| members.iter().any(|m| m.account_id == *uid))
        {
            return None;
        }
        let mut s = store::RootStore::default();
        s.login(sdk::LoginResult {
            account: self.me.clone(),
            ..Default::default()
        });
        s.settings.preferences.team_managers = true;
        s.directory.upsert(model::ContactRow::from_team(&self.team));
        s.directory.select(Some(id.clone()));
        let rev = s.directory.begin_members();
        s.directory.apply_members(id, rev, members);
        Some(s)
    }
    async fn check_roles(&self, expected: &[String]) -> bool {
        for _ in 0..5 {
            if let Some(s) = self.snapshot().await
                && s.directory.members().iter().all(|m| {
                    let expected_role = if m.account_id == self.me {
                        TeamMemberRole::Owner
                    } else if expected.contains(&m.account_id) {
                        TeamMemberRole::Manager
                    } else {
                        TeamMemberRole::Normal
                    };
                    m.member_role == Some(expected_role)
                })
            {
                return true;
            }
            pause().await;
        }
        false
    }
    async fn roles(&self, before: &[String], after: &[String]) -> bool {
        let Some(root) = self.snapshot().await else {
            return false;
        };
        let Some(update) = root.manager_update(&self.team.team_id, before, after) else {
            return false;
        };
        update.execute().await.is_ok() && self.check_roles(after).await
    }
    async fn nickname(&self) -> Option<String> {
        let s = self.snapshot().await?;
        let m = s
            .directory
            .members()
            .iter()
            .find(|m| m.account_id == self.me)?;
        Some(m.team_nick.clone().unwrap_or_default())
    }
    async fn set_nickname(&self, name: &str) -> bool {
        let Some(s) = self.snapshot().await else {
            return false;
        };
        let Some(req) = s
            .directory
            .member_request(name, store::MemberAction::SetNick)
        else {
            return false;
        };
        if req.execute().await.is_err() {
            return false;
        }
        for _ in 0..5 {
            pause().await;
            if self.nickname().await.as_deref() == Some(name) {
                return true;
            }
        }
        false
    }
}

#[test]
#[ignore = "temporarily promotes test members, sets a group nickname and sends a message"]
fn group_roles_and_nick() {
    assert_eq!(env::var("NIM_TEST_ROLES").as_deref(), Ok("1"));
    smol::block_on(async {
        let test = isolated_team().await;
        assert_eq!(test.ids[0], test.me);
        let peers = &test.ids[1..];
        let baseline = test.check_roles(&[]).await;
        println!("ROUNDTRIP roles both_normal={baseline}");
        assert!(baseline, "expected two regular members before role changes");
        let promote = test.roles(&[], peers).await;
        let demote = promote && test.roles(peers, &[]).await;
        let swap = demote
            && test.roles(&[], &peers[..1]).await
            && test.roles(&peers[..1], &peers[1..]).await;
        let mut restored = false;
        for _ in 0..3 {
            if let Some(s) = test.snapshot().await {
                let managers: Vec<_> = s
                    .directory
                    .members()
                    .iter()
                    .filter(|m| {
                        m.member_role == Some(TeamMemberRole::Manager)
                            && peers.contains(&m.account_id)
                    })
                    .map(|m| m.account_id.clone())
                    .collect();
                if managers.is_empty() {
                    restored = test.check_roles(&[]).await;
                    break;
                }
                if test.roles(&managers, &[]).await {
                    restored = true;
                    break;
                }
            }
            pause().await;
        }
        println!(
            "ROUNDTRIP roles promote={promote} demote={demote} swap={swap} restored={restored}"
        );
        assert!(restored);
        let before = test.nickname().await.unwrap();
        assert!(before.is_empty(), "nickname already set, skip mutation");
        let nick = "Rune 群昵称";
        let saved = test.set_nickname(nick).await;
        let mut display = false;
        if saved
            && let Some(mut root) = test.snapshot().await
            && let Ok(service) = Client::message_service()
            && let Ok(text) = Message::text("Rune 群昵称显示验收")
        {
            let chat = model::team_conversation_id(&test.me, &test.team.team_id);
            root.messages.select(chat.clone());
            let version = root.messages.begin_roster();
            root.messages
                .set_roster(&chat, version, root.directory.members().to_vec());
            if let Ok(sent) = service
                .send_message(&text, &chat, &Default::default(), None)
                .await
            {
                root.messages.apply_messages(vec![sent.message]);
                display = root
                    .messages
                    .rows()
                    .first()
                    .is_some_and(|row| root.message_sender(row) == nick);
            }
        }
        let mut cleared = false;
        for _ in 0..3 {
            match test.nickname().await.as_deref() {
                Some("") => {
                    cleared = true;
                    break;
                }
                Some(name) if name == nick => {
                    if test.set_nickname("").await {
                        cleared = true;
                        break;
                    }
                }
                Some(_) => break,
                None => pause().await,
            }
        }
        println!("ROUNDTRIP nick saved={saved} display={display} cleared={cleared}");
        assert!(promote && demote && swap && saved && display && cleared);
    });
}

#[test]
#[ignore = "uploads and recalls two generated attachments in an isolated team"]
fn media_recall() {
    assert_eq!(env::var("NIM_TEST_MEDIA_RECALL").as_deref(), Ok("1"));
    smol::block_on(async {
        let test = isolated_team().await;
        assert_eq!(test.ids[0], test.me);
        let chat = model::team_conversation_id(&test.me, &test.team.team_id);
        let mut messages = store::MessageStore::default();
        messages.select(chat.clone());
        let root = tempfile::tempdir().unwrap();
        let mut ok = true;
        for (kind, suffix, size) in [("image", "png", (96, 64)), ("file", "txt", (0, 0))] {
            let name = format!("Rune-{}.{}", uuid::Uuid::new_v4().simple(), suffix);
            let path = root.path().join(&name);
            if kind == "image" {
                image::RgbImage::from_fn(96, 64, |x, y| image::Rgb([x as u8, 119, y as u8]))
                    .save(&path)
                    .unwrap();
            } else {
                std::fs::write(&path, "Rune UIKit 文件撤回验收").unwrap();
            }
            let bytes = std::fs::read(&path).unwrap();
            assert!(messages.pick_attachment(kind, path, size));
            let request = messages.begin_send().unwrap();
            let sent = request.execute(None).await.unwrap();
            assert!(sent.is_self && sent.sender_id == test.me && sent.conversation_id == chat);
            let id = sent.message_client_id.clone();
            assert!(messages.finish_send(request, Some(sent)));
            let downloaded = messages
                .get(&id)
                .and_then(|m| m.attachment.as_ref())
                .is_some_and(|a| {
                    a.name == name
                        && sdk::download_nos(&a.url, 1024 * 1024).is_ok_and(|data| data == bytes)
                });
            let revoke = messages
                .action(&id, store::MessageAction::Revoke, &test.me)
                .unwrap();
            let ack = revoke.execute().await.is_ok();
            messages.finish_action(revoke, ack);
            let hidden = messages
                .get(&id)
                .is_some_and(|m| m.recalled && m.attachment.is_none())
                && !messages.can_reedit(&id);
            println!("ROUNDTRIP {kind} downloaded={downloaded} revoke={ack} hidden={hidden}");
            ok &= downloaded && ack && hidden;
        }
        assert!(ok);
    });
}
