//! Repeatable event-to-quiescence benchmark. No system windows, SDK or credentials.
use super::*;
use std::time::Instant;

#[gpui::test]
#[ignore = "opt-in timing benchmark, run with --release --ignored --nocapture"]
fn conversation_latency(cx: &mut TestAppContext) {
    let count = std::env::var("RUNE_PERF_ROWS").map_or(1000, |n| n.parse::<usize>().unwrap());
    let samples = std::env::var("RUNE_PERF_SAMPLES").map_or(100, |n| n.parse::<usize>().unwrap());
    assert!(count >= 50 && samples >= 20);
    let (view, cx) = shell(cx);
    let chat = p2p_conversation_id("me", "alice");
    let other = p2p_conversation_id("me", "bob");
    let messages = |chat: &str| {
        (0..count)
            .map(|i| Message {
                conversation_id: chat.into(),
                message_client_id: format!("{chat}-msg-{i}"),
                create_time: 1_700_000_000_000 + i as u64 * 1000,
                sender_id: "alice".into(),
                text: format!(
                    "项目进度更新 {i}{}",
                    if i % 3 == 0 {
                        "\n请查看最新的会议记录和任务安排。"
                    } else {
                        ""
                    }
                ),
                ..Default::default()
            })
            .collect::<Vec<_>>()
    };
    let history = messages(&chat);
    let start = Instant::now();
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.store
                .conversations
                .replace((0..count.max(1000)).map(|i| model::ConversationRow {
                    id: match i {
                        0 => chat.clone(),
                        1 => other.clone(),
                        _ => p2p_conversation_id("me", &format!("peer{i}")),
                    },
                    title: format!("项目组 {i}"),
                    subtitle: format!("会话预览 {i}"),
                    updated_at: 1_700_000_000_000 - i as u64 * 1000,
                    ..Default::default()
                }));
            app.select_conversation(chat.clone(), cx);
            let store = &mut app.store.messages;
            store.accept_latest(store.revision(), history);
            app.message_scroll.scroll_to_bottom();
        })
    });
    cx.run_until_parked();
    println!("initial rows={count} us={}", start.elapsed().as_micros());
    assert!(target(&format!("bubble-{}", count - 1)).enabled);
    click(cx, "message-composer");
    let wheel = |cx: &mut VisualTestContext, position, dy| {
        cx.simulate_event(gpui::ScrollWheelEvent {
            position,
            delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(dy))),
            ..Default::default()
        });
        cx.run_until_parked();
    };
    for scene in ["input", "messages", "conversations", "switch"] {
        let position = if scene == "conversations" {
            target("conversation-1").bounds.center()
        } else {
            cx.update(|_, cx| view.read(cx).message_scroll.bounds().center())
        };
        if matches!(scene, "messages" | "conversations") {
            cx.simulate_mouse_move(position, None, Default::default());
            cx.run_until_parked();
        }
        let mut times = Vec::new();
        for i in 0..samples + 5 {
            let id = if i % 2 == 0 { &other } else { &chat };
            let batch = if scene == "switch" {
                Some(messages(id))
            } else {
                None
            };
            let start = Instant::now();
            match scene {
                "input" => {
                    cx.simulate_input("测");
                    cx.run_until_parked();
                }
                "messages" => wheel(cx, position, 44.),
                "conversations" => wheel(cx, position, -44.),
                "switch" => {
                    cx.update(|_, cx| {
                        view.update(cx, |app, cx| {
                            app.select_conversation(id.clone(), cx);
                            let store = &mut app.store.messages;
                            store.accept_latest(store.revision(), batch.unwrap());
                            app.message_scroll.scroll_to_bottom();
                        })
                    });
                    cx.run_until_parked();
                }
                _ => unreachable!(),
            }
            if i >= 5 {
                times.push(start.elapsed().as_micros())
            }
        }
        match scene {
            "input" => cx.update(|_, cx| {
                assert_eq!(
                    view.read(cx).store.messages.draft().chars().count(),
                    samples + 5
                )
            }),
            "messages" => cx.update(|_, cx| assert!(!view.read(cx).near_latest())),
            "conversations" => assert!(
                !ui::targets::snapshot()
                    .iter()
                    .any(|t| t.key == "conversation-0")
            ),
            "switch" => assert!(target(&format!("bubble-{}", count - 1)).enabled),
            _ => unreachable!(),
        }
        println!("samples scene={scene} rows={count} us={times:?}");
        times.sort_unstable();
        let percentile = |p: usize| times[(samples * p).div_ceil(100) - 1];
        println!(
            "latency scene={scene} rows={count} p50={} p95={} p99={} max={} us",
            percentile(50),
            percentile(95),
            percentile(99),
            times.last().unwrap()
        );
    }
}
