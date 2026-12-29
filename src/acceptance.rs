//! Opt-in native SDK check. Each invocation owns one SDK instance and a
//! separate data directory. No window activation or system input is needed.
use super::*;
use crate::model::ConversationRow;
use nim::{Client, Message, TeamType};
use std::env;

#[test]
#[ignore = "requires a private NIM test environment and three test accounts"]
fn native_accounts() {
    assert_eq!(env::var("NIM_NATIVE_TEST").as_deref(), Ok("1"));
    let profile =
        sdk::load_saved_login(&PathBuf::from(env::var_os("NIM_TEST_PROFILE_DIR").unwrap()))
            .expect("missing test profile");
    let account = env::var("NIM_ACCOUNT").unwrap();
    let participants: [String; 3] = env::var("NIM_TEST_ACCOUNTS")
        .unwrap()
        .split(',')
        .map(String::from)
        .collect::<Vec<_>>()
        .try_into()
        .expect("need three accounts");
    assert!(participants.contains(&account));
    let data = sdk::data_dir();
    assert!(env::var_os("NIM_DATA_DIR").is_some() && data.ends_with(&account));
    smol::block_on(async {
        let login = sdk::login(profile.app_key, account.clone(), profile.token, data)
            .await
            .expect("test login failed");
        assert!(login.account == account);
        let res = check(&account, &participants).await;
        sdk::logout();
        res.unwrap();
    });
}

async fn check(
    account: &str,
    participants: &[String; 3],
) -> Result<(), Box<dyn std::error::Error>> {
    smol::Timer::after(Duration::from_secs(2)).await;
    if env::var("NIM_TEST_ROBOTS").as_deref() == Ok("1") {
        match store::RobotStore::list().await {
            Ok(rows) => {
                println!("CHECK bots count={}", rows.len());
                for bot in rows {
                    let result = Client::topic_service()?
                        .get_topic_list_by_option(&nim::TopicListOption {
                            conversation_id: model::p2p_conversation_id(account, &bot.id),
                            direction: nim::QueryDirection::Desc,
                            limit: 15,
                            ..Default::default()
                        })
                        .await?;
                    println!("CHECK topics count={}", result.topic_list.len());
                    if let Some(topic) = result.topic_list.into_iter().next() {
                        let history = Client::topic_service()?
                            .get_topic_message_list(&nim::TopicMessageListOption {
                                topic,
                                limit: 15,
                                direction: nim::QueryDirection::Desc,
                                ..Default::default()
                            })
                            .await?;
                        println!("CHECK topic history count={}", history.reply_list.len());
                    }
                }
            }
            Err(e) => {
                println!("CHECK bots error={}", e.code);
                return Err(e.into());
            }
        }
    }
    let service = Client::friend_service()?;
    let peers = participants
        .iter()
        .filter(|id| *id != account)
        .cloned()
        .collect::<Vec<_>>();
    let friends = service.check_friend(&peers).await?;
    let requests = service
        .get_add_application_list(&nim::FriendAddApplicationQueryOption {
            status: vec![nim::FriendAddApplicationStatus::Init],
            ..Default::default()
        })
        .await?
        .infos;
    let step = env::var("NIM_TEST_STEP").unwrap_or_default();
    let owner = &participants[0];
    for peer in peers {
        let found = sdk::find_user(&peer).await?.is_some();
        let incoming = requests
            .iter()
            .find(|r| r.applicant_account_id == peer && r.recipient_account_id == account);
        let outgoing = requests
            .iter()
            .any(|r| r.applicant_account_id == account && r.recipient_account_id == peer);
        let friend = friends.get(&peer).copied().unwrap_or_default();
        println!(
            "CHECK peer found={found} friend={friend} incoming={} outgoing={outgoing}",
            incoming.is_some()
        );
        assert!(found);
        if !friend && step == "connect" && (account == owner || &peer == owner) {
            if let Some(request) = incoming {
                service.accept_add_application(request).await?;
                println!("PASS accepted friend request");
            } else if account == owner && !outgoing {
                sdk::request_friend(&peer).await?;
                println!("PASS sent friend request");
            }
        }
    }
    if let Ok(group) = env::var("NIM_TEST_MERGE_GROUP") {
        check_history_pages(model::team_conversation_id(account, &group)).await?;
        println!("CHECK history pages: older + newer");
        if let Ok(phase) = env::var("NIM_TEST_RECEIPT") {
            check_receipt(account, participants, &group, &phase).await?;
        }
        if env::var("NIM_TEST_REACTION").as_deref() == Ok("roundtrip") && account == owner {
            let members = sdk::group_members(&group, TeamType::Normal).await?;
            assert!(
                members.len() == 3
                    && participants
                        .iter()
                        .all(|id| members.iter().any(|m| &m.account_id == id))
            );
            check_reaction(
                account,
                model::team_conversation_id(account, &group),
                &env::var("NIM_TEST_RUN")?,
            )
            .await
            .inspect_err(|e| println!("CHECK reaction SDK error {}", e.code))?;
        }
    }
    if !matches!(step.as_str(), "create" | "reply" | "verify") {
        return Ok(());
    }
    let run = env::var("NIM_TEST_RUN")?;
    assert!(!run.is_empty() && run.len() <= 12 && run.chars().all(|c| c.is_ascii_alphanumeric()));
    let name = format!("Rune 联调 {run}");
    let contacts = sdk::load_contacts(account).await.rows;
    for id in participants {
        if id != account && (id == owner || account == owner) {
            assert!(
                contacts.iter().any(|c| c.kind == "好友" && &c.id == id),
                "friend list missing {id}"
            );
        }
    }
    let ts = Client::team_service()?;
    let teams = ts.get_joined_team_list(&[TeamType::Normal]).await?;
    let team = if let Some(existing) = teams.into_iter().find(|t| t.name == name) {
        existing
    } else {
        assert!(account == owner && step == "create", "test group missing");
        let result = sdk::create_group(name, None, &participants[1..]).await?;
        assert!(result.failed_list.is_empty(), "some invitations failed");
        result.team
    };
    let mut members = sdk::group_members(&team.team_id, team.team_type).await?;
    members.sort_by_key(|m| m.account_id.clone());
    let mut expected = participants.clone();
    expected.sort();
    assert!(
        members.iter().map(|m| &m.account_id).eq(expected.iter()),
        "unexpected member list; do not send"
    );
    let group = model::team_conversation_id(account, &team.team_id);
    println!("PASS friends + team with {} members", members.len());
    let group_text = format!("群聊同步验收 · {run}");
    let p2p_text = format!("单聊同步验收 · {run}");
    let peer = if account == owner {
        &participants[2]
    } else {
        owner
    };
    let direct = p2p_conversation_id(account, peer);
    match step.as_str() {
        "create" if account == owner => {
            send(&direct, &p2p_text, None).await?;
            send(&group, &group_text, None).await?;
            println!("PASS direct and group sent");
        }
        "reply" if account != owner => {
            let received = receive(&group, owner, &group_text).await?;
            send(&group, &format!("{account} 收到 · {run}"), Some(&received)).await?;
            if account == participants[2] {
                let received = receive(&direct, owner, &p2p_text).await?;
                send(&direct, &format!("单聊已收到 · {run}"), Some(&received)).await?;
            }
            println!("PASS history, unread reset and reply");
        }
        "verify" if account == owner => {
            for peer in &participants[1..] {
                receive(&group, peer, &format!("{peer} 收到 · {run}")).await?;
            }
            receive(&direct, &participants[2], &format!("单聊已收到 · {run}")).await?;
            let conversations = Client::local_conversation_service()?;
            let pinned = conversations.get_conversation(&group).await?.stick_top;
            conversations
                .stick_top_conversation(&group, !pinned)
                .await?;
            let updated = conversations.get_conversation(&group).await?;
            conversations.stick_top_conversation(&group, pinned).await?;
            assert_ne!(updated.stick_top, pinned);
            println!("PASS all replies received, group pin toggled and restored");
        }
        _ => panic!("unexpected test role"),
    }
    Ok(())
}

async fn send(id: &str, text: &str, reply: Option<&Message>) -> nim::Result<()> {
    let ms = Client::message_service()?;
    let msg = Message::text(text)?;
    let sent = if let Some(source) = reply {
        assert_eq!(source.conversation_id, id);
        ms.reply_message(&msg, source, &Default::default(), None)
            .await?
    } else {
        ms.send_message(&msg, id, &Default::default(), None).await?
    };
    assert_eq!(sent.message.conversation_id, id);
    assert_eq!(sent.message.text, text);
    Ok(())
}

async fn receive(id: &str, from: &str, text: &str) -> nim::Result<Message> {
    let ms = Client::message_service()?;
    let cs = Client::local_conversation_service()?;
    let option = nim::MessageListOption {
        conversation_id: id.into(),
        limit: 100,
        reverse: true,
        ..Default::default()
    };
    for _ in 0..8 {
        let history = ms.get_message_list(&option).await?;
        if let Some(message) = history
            .into_iter()
            .find(|m| m.text == text && m.sender_id == from && m.conversation_id == id)
        {
            let row = ConversationRow::from_local(&cs.get_conversation(id).await?);
            println!(
                "CHECK {id} from {from} unread={} preview={}",
                row.unread,
                row.subtitle == text
            );
            cs.mark_conversation_read(id).await?;
            assert_eq!(cs.get_conversation(id).await?.unread_count, 0);
            return Ok(message);
        }
        smol::Timer::after(Duration::from_millis(500)).await;
    }
    panic!("missing expected message from {from}")
}

// Reopen a middle message from the existing fixture as an isolated search hit.
// Both adjacent pages must be supplied by the native SDK, without seeding any messages.
async fn check_history_pages(chat: String) -> nim::Result<()> {
    let mut history = store::MessageStore::history(chat.clone()).await?;
    history.sort_by_key(|m| m.create_time);
    let pivot = history
        .iter()
        .enumerate()
        .find(|(i, m)| {
            *i > 0
                && i + 2 < history.len()
                && m.message_type == nim::MessageType::Text
                && history[*i - 1].create_time < m.create_time
                && history[*i + 1].create_time > m.create_time
        })
        .map(|(i, _)| i)
        .expect("existing test group needs at least four messages");
    // Read a real favorites page, then convert known group fixtures in memory.
    // Message::forward only constructs a fresh message. No send or favorite write.
    let mut app = store::RootStore::default();
    let page = app.collections.begin(false).unwrap();
    let result = page.load().await?;
    assert!(app.collections.finish(page, Some(result)));
    for source in history
        .iter()
        .filter(|m| {
            matches!(
                m.message_type,
                nim::MessageType::Text | nim::MessageType::Image
            )
        })
        .take(12)
    {
        let row = model::ChatMessage::from_sdk(source);
        let store::CollectionChange::Add(params) =
            store::RootStore::default().favorite_change(&row)
        else {
            panic!()
        };
        let mut local = store::CollectionStore::default();
        let page = local.begin(false).unwrap();
        let item = nim::Collection {
            collection_id: "offline".into(),
            collection_data: params.collection_data,
            ..Default::default()
        };
        local.finish(
            page,
            Some(nim::CollectionListResult {
                total_count: 1,
                collection_list: vec![item],
            }),
        );
        let Some(store::ForwardRequest::Single(original)) = local.forward("offline") else {
            panic!("fixture not forwardable")
        };
        let forwarded = Message::forward(&original)?;
        assert_eq!(forwarded.message_type, source.message_type);
        assert_eq!(forwarded.text, source.text);
        assert_ne!(forwarded.message_client_id, source.message_client_id);
        if let Some(attachment) = row.attachment {
            assert_eq!(
                model::AttachmentPreview::from_message(&forwarded)
                    .unwrap()
                    .url,
                attachment.url
            );
        }
    }
    let mut data = store::MessageStore::default();
    data.select(chat);
    data.accept_latest(data.revision(), vec![history.last().unwrap().clone()]);
    assert!(data.accept_context(
        data.revision(),
        &history[pivot].message_client_id,
        vec![history[pivot].clone()]
    ));
    assert_eq!(data.rows().len(), 1);
    for (direction, index) in [
        (nim::QueryDirection::Desc, pivot - 1),
        (nim::QueryDirection::Asc, pivot + 1),
    ] {
        let request = data.begin_page(direction).unwrap();
        let page = request.load().await?;
        assert!(
            page.iter()
                .any(|m| m.message_client_id == history[index].message_client_id),
            "missing adjacent message in {direction:?} query"
        );
        assert!(data.finish_page(request, Ok(page))?);
    }
    assert!(!data.has_newer());
    assert!(
        history
            .iter()
            .all(|m| data.get(&m.message_client_id).is_some())
    );
    Ok(())
}

// This optional roundtrip operates only on our own synthetic group fixture.
// Leave existing reactions untouched and undo our write before checking assertions.
async fn check_reaction(account: &str, chat: String, run: &str) -> nim::Result<()> {
    let text = format!("群聊同步验收 · {run}");
    let message = store::MessageStore::history(chat.clone())
        .await?
        .into_iter()
        .find(|m| m.sender_id == account && m.text == text && m.conversation_id == chat)
        .expect("expected group fixture");
    let service = Client::message_service()?;
    let index = ui::emoji::LIKE;
    let contains = async || -> nim::Result<bool> {
        let entries = service
            .get_quick_comment_list(std::slice::from_ref(&message))
            .await?;
        Ok(entries
            .values()
            .flatten()
            .any(|c| c.operator_id == account && c.index == u64::from(index)))
    };
    assert!(!contains().await?, "preserve pre-existing reaction");
    let id = &message.message_client_id;
    let mut data = store::MessageStore::default();
    data.select(chat.clone());
    data.accept_latest(data.revision(), vec![message.clone()]);
    let add = data
        .action(
            id,
            store::MessageAction::React { index, add: true },
            account,
        )
        .unwrap();
    add.execute().await?;
    data.finish_action(add, true);
    println!("CHECK reaction added");
    let mut readback = store::MessageStore::default();
    readback.select(chat);
    readback.accept_latest(readback.revision(), vec![message.clone()]);
    let query = readback.interactions().unwrap();
    let snapshot = query.load().await;
    let remove = data
        .action(
            id,
            store::MessageAction::React { index, add: false },
            account,
        )
        .unwrap();
    let mut result = remove.execute().await;
    if result.is_err() && contains().await? {
        result = remove.execute().await;
    }
    result?;
    println!("CHECK reaction removed");
    readback.accept_interactions(query, snapshot?);
    data.finish_action(remove, true);
    assert!(!contains().await?);
    assert!(
        readback
            .get(id)
            .unwrap()
            .quick_comments
            .contains(&(account.to_string(), index.into())),
        "reaction missing in server snapshot"
    );
    println!("CHECK reaction roundtrip and original state restored");
    Ok(())
}

/// Read-only cloud probe with its own temporary SDK files. It does not change
/// the normal test profile, create groups, or mark any conversations read.
#[test]
#[ignore = "requires explicit NIM_TEST_CLOUD_SNAPSHOT=1 and an enrolled test account"]
fn native_cloud_snapshot() {
    assert_eq!(env::var("NIM_TEST_CLOUD_SNAPSHOT").as_deref(), Ok("1"));
    let profile =
        sdk::load_saved_login(&PathBuf::from(env::var_os("NIM_TEST_PROFILE_DIR").unwrap()))
            .expect("missing test profile");
    let account = env::var("NIM_ACCOUNT").unwrap();
    assert!(
        env::var("NIM_TEST_ACCOUNTS")
            .unwrap()
            .split(',')
            .any(|id| id == account)
    );
    let root = tempfile::tempdir().unwrap();
    let prefs = sdk::Preferences {
        conversations: sdk::ConversationMode::Cloud,
        ..Default::default()
    };
    prefs.save(root.path(), &profile.app_key, &account).unwrap();
    smol::block_on(async {
        let login = sdk::login(
            profile.app_key,
            account,
            profile.token,
            root.path().to_owned(),
        )
        .await;
        let Ok(login) = login else {
            panic!("cloud login failed")
        };
        assert_eq!(login.preferences, prefs);
        let mut stream = store::events::subscribe(login.preferences.conversations);
        let deadline = smol::Timer::after(Duration::from_secs(4));
        futures_util::pin_mut!(deadline);
        while let futures_util::future::Either::Left((Some(event), _)) =
            futures_util::future::select(stream.next(), &mut deadline).await
        {
            if matches!(
                event,
                Ok(store::events::Event::Cloud(
                    nim::ConversationEvent::SyncFinished
                ))
            ) {
                break;
            }
        }
        let snapshot = login.preferences.conversations.snapshot().await;
        let groups = store::ConversationStore::load_groups().await;
        drop(stream);
        sdk::logout();
        match (snapshot, groups) {
            (Ok(rows), Ok(groups)) => {
                assert!(rows.iter().all(|r| !r.id.is_empty()));
                println!(
                    "PASS cloud snapshot rows={} groups={}",
                    rows.len(),
                    groups.len()
                );
            }
            (rows, groups) => panic!(
                "cloud status rows={:?} groups={:?}",
                rows.err().map(|e| e.code),
                groups.err().map(|e| e.code)
            ),
        }
    });
}

// A single, named receipt fixture. The read-only phases never create data.
async fn check_receipt(
    account: &str,
    participants: &[String; 3],
    group: &str,
    phase: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let run = env::var("NIM_TEST_RUN")?;
    assert!(!run.is_empty() && run.len() <= 12 && run.chars().all(|c| c.is_ascii_alphanumeric()));
    let name = format!("Rune 联调 {run}");
    let owner = &participants[0];
    let team = Client::team_service()?
        .get_joined_team_list(&[TeamType::Normal])
        .await?
        .into_iter()
        .find(|team| team.team_id == group && team.name == name)
        .expect("expected test group");
    let mut members = sdk::group_members(&team.team_id, TeamType::Normal).await?;
    members.sort_by_key(|m| m.account_id.clone());
    let mut expected = participants.clone();
    expected.sort();
    assert!(
        members.iter().map(|m| &m.account_id).eq(expected.iter())
            && expected.windows(2).all(|w| w[0] != w[1])
    );
    let chat = model::team_conversation_id(account, group);
    let text = format!("群消息已读回执验收 · {run}");
    let mut data = store::MessageStore::default();
    data.select(chat.clone());
    let history = store::MessageStore::history(chat.clone()).await?;
    let existing = history
        .iter()
        .find(|m| m.sender_id == *owner && m.conversation_id == chat && m.text == text);
    if phase == "inspect" {
        let enabled = history
            .iter()
            .filter(|m| {
                m.sender_id == *owner
                    && m.text.contains(&run)
                    && m.message_config.read_receipt_enabled
            })
            .count();
        println!(
            "CHECK receipt fixtures={enabled} marker={}",
            existing.is_some()
        );
        return Ok(());
    }
    if phase == "seed" && account == owner && existing.is_none() {
        assert!(
            history.len() < 100
                && history
                    .iter()
                    .any(|m| m.sender_id == *owner && m.text == format!("群聊同步验收 · {run}"))
        );
        data.set_draft(text);
        let request = data.begin_send().unwrap();
        let sent = request
            .execute(None)
            .await
            .map_err(|_| "receipt fixture send failed")?;
        assert!(sent.message_config.read_receipt_enabled);
        assert!(data.finish_send(request, Some(sent)));
        println!("CHECK receipt fixture created");
        return Ok(());
    }
    let source = existing.expect("missing receipt fixture");
    assert!(source.message_config.read_receipt_enabled);
    let id = &source.message_client_id;
    data.accept_latest(data.revision(), vec![source.clone()]);
    if phase == "ack" && account != owner {
        let batches = data.begin_read_receipts();
        assert!(batches.len() == 1 || source.message_status.read_receipt_sent);
        for batch in batches {
            batch
                .send()
                .await
                .inspect_err(|e| println!("CHECK receipt error={}", e.code))?;
            data.finish_read_receipts(batch, true);
        }
        assert!(data.begin_read_receipts().is_empty());
        println!("CHECK receipt acknowledged");
    } else if phase == "verify" && account == owner {
        let query = data.interactions().unwrap();
        let result = query.load().await?;
        data.accept_interactions(query, result);
        let request = data.begin_receipt_detail(id).unwrap();
        let response = request
            .load()
            .await
            .inspect_err(|e| println!("CHECK receipt error={}", e.code))?;
        let r = &response.read_receipt;
        println!(
            "CHECK receipt read={} unread={} listed={} batch={} client_match={} chat_match={}",
            r.read_count,
            r.unread_count,
            response.read_account_list.len(),
            data.get(id).unwrap().team_receipt.is_some(),
            r.message_client_id == *id,
            r.conversation_id == chat
        );
        data.finish_receipt_detail(request, Some(response));
        let Some(store::ReceiptState::Loaded(detail)) = data.receipt_detail(id) else {
            panic!("receipt detail rejected")
        };
        let count = env::var("NIM_TEST_READ_COUNT")
            .unwrap_or_else(|_| "2".into())
            .parse::<u32>()?;
        assert_eq!(detail.read_receipt.read_count, count);
        assert_eq!(detail.read_receipt.unread_count, 2 - count);
        assert_eq!(
            data.get(id)
                .unwrap()
                .team_receipt
                .as_ref()
                .unwrap()
                .read_count,
            count
        );
        for (i, peer) in participants[1..].iter().enumerate() {
            assert_eq!(detail.read_account_list.contains(peer), i < count as usize);
            assert_eq!(
                detail.unread_account_list.contains(peer),
                i >= count as usize
            );
        }
    }
    Ok(())
}

/// Local-only fixture: never send the generated messages or change a conversation preview.
#[test]
#[ignore = "requires a private native test profile and two test accounts"]
fn local_history_pages() {
    assert_eq!(env::var("NIM_NATIVE_TEST").as_deref(), Ok("1"));
    let profile =
        sdk::load_saved_login(&PathBuf::from(env::var_os("NIM_TEST_PROFILE_DIR").unwrap()))
            .unwrap();
    let accounts = env::var("NIM_TEST_ACCOUNTS").unwrap();
    let mut ids = accounts.split(',');
    let me = ids.next().unwrap().to_string();
    let other = ids.next().unwrap();
    assert!(!other.is_empty() && other != me);
    let dir = tempfile::tempdir().unwrap();
    smol::block_on(async {
        sdk::login(
            profile.app_key,
            me.clone(),
            profile.token,
            dir.path().to_owned(),
        )
        .await
        .unwrap();
        let chat = model::p2p_conversation_id(&me, other);
        let key = format!("qa{}", uuid::Uuid::new_v4().simple());
        let svc = Client::message_service().unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        for i in 0..125 {
            let m = Message::text(&format!("{key} {i:03}")).unwrap();
            svc.insert_message_to_local_ex(
                &m,
                &nim::MessageInsertParams {
                    conversation_id: chat.clone(),
                    sender_id: Some(me.clone()),
                    create_time: Some(now - 200000 + i * 1000),
                    last_message_update_enabled: false,
                    unread_enabled: false,
                },
            )
            .await
            .unwrap();
        }
        let mut store = store::MessageStore::default();
        store.select(chat.clone());
        let query = store.begin_search(&key, false).unwrap();
        let first = query.execute().await.unwrap();
        store.finish_search(query, Ok(first));
        assert_eq!(store.search_results().len(), 100);
        let query = store.next_search_page().unwrap();
        let page = query.execute().await.unwrap();
        store.finish_search(query, Ok(page));
        assert_eq!(store.search_results().len(), 125);
        assert!(!store.has_next_page());
        assert!(
            store
                .search_results()
                .windows(2)
                .all(|r| r[0].timestamp > r[1].timestamp)
        );
        let anchor = store.search_results()[62].source.clone();
        let around = store::MessageStore::surrounding_history(anchor, false)
            .await
            .unwrap();
        println!("CHECK-HISTORY 100 + 25, context={}", around.len());
        assert_eq!(around.len(), 101);
        let name = format!("{}.txt", uuid::Uuid::new_v4().simple());
        let file = dir.path().join(&name);
        std::fs::write(&file, b"local fixture").unwrap();
        let attachment = Message::file(file.to_str().unwrap(), &name, "nim_default_im").unwrap();
        svc.insert_message_to_local_ex(
            &attachment,
            &nim::MessageInsertParams {
                conversation_id: chat,
                sender_id: Some(me),
                create_time: Some(now - 1000),
                last_message_update_enabled: false,
                unread_enabled: false,
            },
        )
        .await
        .unwrap();
        let query = store.begin_search(&name, false).unwrap();
        let page = query.execute().await.unwrap();
        store.finish_search(query, Ok(page));
        println!(
            "CHECK-HISTORY file matches={}",
            store.search_results().len()
        );
        assert_eq!(store.search_results().len(), 1);
        sdk::logout();
    });
}

/// Opt-in end-to-end forwarding test. Only the two configured peer accounts receive messages.
#[test]
#[ignore = "sends synthetic messages to two explicitly configured test peers"]
fn individual_forward_delivery() {
    assert_eq!(env::var("NIM_NATIVE_TEST").as_deref(), Ok("1"));
    let label = env::var("NIM_TEST_FORWARD_RUN").unwrap();
    assert!(!label.is_empty());
    let profile =
        sdk::load_saved_login(&PathBuf::from(env::var_os("NIM_TEST_PROFILE_DIR").unwrap()))
            .unwrap();
    let accounts = env::var("NIM_TEST_ACCOUNTS").unwrap();
    let ids: Vec<_> = accounts.split(',').collect();
    let me = env::var("NIM_ACCOUNT").unwrap();
    assert!(
        ids.len() == 3
            && ids.contains(&me.as_str())
            && ids.iter().all(|s| !s.is_empty())
            && ids[0] != ids[1]
            && ids[0] != ids[2]
            && ids[1] != ids[2]
    );
    let dir = sdk::data_dir();
    assert!(env::var_os("NIM_DATA_DIR").is_some() && dir.ends_with(&me));
    smol::block_on(async {
        sdk::login(profile.app_key, me.clone(), profile.token, dir)
            .await
            .unwrap();
        smol::Timer::after(Duration::from_secs(2)).await;
        let fixture =
            ["第一条", "第二条", "附加留言"].map(|s| format!("Rune 逐条转发验收 · {label} · {s}"));
        if me == ids[0] {
            let mut state = store::RootStore::default();
            let chat = model::p2p_conversation_id(&me, ids[1]);
            state.messages.select(chat.clone());
            let mut src = Vec::new();
            for (i, text) in fixture[..2].iter().enumerate() {
                let mut m = Message::text(text).unwrap();
                m.conversation_id = chat.clone();
                m.sender_id = me.clone();
                m.create_time = 100 + i as u64;
                src.push(m);
            }
            let first = src[0].message_client_id.clone();
            let second = src[1].message_client_id.clone();
            state.messages.apply_messages(src);
            state.messages.begin_selection(&second);
            state.messages.toggle_selected(&first);
            let selected = state.forward_selection(true).unwrap();
            let req = state.individual_forward(&selected).unwrap();
            let targets = [ids[1], ids[2], ids[1]]
                .into_iter()
                .map(|id| model::p2p_conversation_id(&me, id))
                .collect();
            let result = req.send(targets, fixture[2].clone()).await.unwrap();
            assert!(result.failures.is_empty());
            assert_eq!(result.sent.len(), 6);
        } else {
            let chat = model::p2p_conversation_id(&me, ids[0]);
            let mut found = Vec::new();
            for _ in 0..12 {
                let history = Client::message_service()
                    .unwrap()
                    .get_message_list(&nim::MessageListOption {
                        conversation_id: chat.clone(),
                        limit: 50,
                        reverse: true,
                        ..Default::default()
                    })
                    .await
                    .unwrap();
                found = history
                    .into_iter()
                    .filter(|m| m.sender_id == ids[0] && fixture.contains(&m.text))
                    .collect::<Vec<_>>();
                if found.len() >= 3 {
                    break;
                }
                smol::Timer::after(Duration::from_millis(500)).await;
            }
            found.sort_by_key(|m| m.create_time);
            assert_eq!(
                found.into_iter().map(|m| m.text).collect::<Vec<_>>(),
                fixture
            );
        }
        sdk::logout();
    });
}

mod roundtrip;
