mod common;

use common::{direct, echo, fixture, group, message, person, text};
use im_model::{END_TO_END, MessageKind, MessageState};
use im_store::{Cursor, IncomingMessage, Recalled};

fn cursor(last_id: &str) -> Cursor {
    Cursor {
        cmd: 510,
        sub: 1,
        last_id: last_id.into(),
        history: false,
    }
}

#[tokio::test]
async fn same_server_id_twice_is_one_row() {
    let f = fixture();
    let a = direct("7");
    let first = f
        .store
        .apply(vec![message(&a, "1", 10, "hi")], None)
        .await
        .unwrap();
    let again = f
        .store
        .apply(vec![message(&a, "1", 10, "hi")], None)
        .await
        .unwrap();

    assert_eq!(first, std::slice::from_ref(&a));
    assert!(again.is_empty(), "nothing changed, so nothing is announced");
    assert_eq!(f.store.window(&a, None, 10).await.unwrap().len(), 1);
}

#[tokio::test]
async fn words_with_open_places_are_mended_when_they_come_again() {
    let f = fixture();
    let a = direct("7");
    let body = async || f.store.window(&a, None, 10).await.unwrap()[0].body.clone();
    let come = async |text| f.store.apply(vec![message(&a, "1", 10, text)], None).await;
    come("Nhắc hẹn: %1$s").await.unwrap();
    assert_eq!(
        come("Nhắc hẹn: họp").await.unwrap(),
        std::slice::from_ref(&a)
    );
    assert_eq!(body().await, "Nhắc hẹn: họp");
    assert!(
        come("khác").await.unwrap().is_empty(),
        "nothing else is changed"
    );
    assert_eq!(body().await, "Nhắc hẹn: họp");
}

#[tokio::test]
async fn places_left_open_long_ago_are_not_shown() {
    let f = fixture();
    let a = group("7");
    let shown = async |id, ts_ms, kind, text| {
        let message = IncomingMessage {
            kind,
            sender_name: "An".into(),
            ..message(&a, id, ts_ms, text)
        };
        f.store.apply(vec![message], None).await.unwrap();
        let body = f.store.window(&a, None, 1).await.unwrap().remove(0).body;
        (
            body,
            f.store.conversations().await.unwrap()[0].preview.clone(),
        )
    };
    let twice = |text: &str| (text.to_owned(), text.to_owned());
    let joined = "%1$s tham gia cuộc bình chọn: %2$s";
    assert_eq!(
        shown("1", 10, MessageKind::Notice, joined).await,
        twice("An tham gia cuộc bình chọn: …")
    );
    // Who sent a reminder is not what it is about.
    assert_eq!(
        shown("2", 20, MessageKind::Drawn, "Nhắc hẹn: %1$s – %2$s").await,
        twice("Nhắc hẹn")
    );
    // Somebody may well write this.
    assert_eq!(
        shown("3", 30, MessageKind::Text, joined).await,
        twice(joined)
    );
}

#[tokio::test]
async fn same_text_and_time_with_different_ids_are_two_rows() {
    let f = fixture();
    let a = direct("7");
    f.store
        .apply(
            vec![message(&a, "1", 10, "ok"), message(&a, "2", 10, "ok")],
            None,
        )
        .await
        .unwrap();
    assert_eq!(f.store.window(&a, None, 10).await.unwrap().len(), 2);
}

#[tokio::test]
async fn same_server_id_in_two_conversations_are_two_rows() {
    let f = fixture();
    let batch = vec![
        message(&direct("7"), "1", 10, "a"),
        message(&group("7"), "1", 10, "b"),
    ];
    assert_eq!(f.store.apply(batch, None).await.unwrap().len(), 2);
    assert_eq!(
        f.store.window(&direct("7"), None, 10).await.unwrap()[0].body,
        "a"
    );
    assert_eq!(
        f.store.window(&group("7"), None, 10).await.unwrap()[0].body,
        "b"
    );
}

#[tokio::test]
async fn sending_goes_through_its_states() {
    let f = fixture();
    let a = direct("7");
    let local_id = f
        .store
        .insert_outgoing(&a, 99, &text("Chào"), 500)
        .await
        .unwrap();
    let row = f.store.window(&a, None, 10).await.unwrap().remove(0);
    assert_eq!(
        (row.local_id, row.client_id, row.state),
        (local_id, Some(99), MessageState::Sending)
    );
    assert!(row.outgoing && row.server_id.is_none());

    f.store
        .set_outgoing_state(99, MessageState::Sent, Some("5001"))
        .await
        .unwrap();
    let row = f.store.window(&a, None, 10).await.unwrap().remove(0);
    assert_eq!(
        (row.server_id.as_deref(), row.state),
        (Some("5001"), MessageState::Sent)
    );
}

#[tokio::test]
async fn echo_merges_whether_it_comes_before_or_after_the_reply() {
    for echo_first in [true, false] {
        let f = fixture();
        let a = direct("7");
        let local_id = f
            .store
            .insert_outgoing(&a, 99, &text("Chào"), 500)
            .await
            .unwrap();
        for step in 0..2 {
            if (step == 0) == echo_first {
                f.store
                    .apply(vec![echo(&a, "5001", 99, "Chào")], None)
                    .await
                    .unwrap();
            } else {
                f.store
                    .set_outgoing_state(99, MessageState::Sent, Some("5001"))
                    .await
                    .unwrap();
            }
        }
        let rows = f.store.window(&a, None, 10).await.unwrap();
        assert_eq!(rows.len(), 1, "echo_first = {echo_first}");
        assert_eq!(
            (rows[0].local_id, rows[0].state),
            (local_id, MessageState::Sent)
        );
        assert_eq!(rows[0].server_id.as_deref(), Some("5001"));
    }
}

#[tokio::test]
async fn a_late_failure_does_not_undo_a_confirmed_message() {
    let f = fixture();
    let a = direct("7");
    f.store
        .insert_outgoing(&a, 99, &text("Chào"), 500)
        .await
        .unwrap();
    f.store
        .apply(vec![echo(&a, "5001", 99, "Chào")], None)
        .await
        .unwrap();
    f.store
        .set_outgoing_state(99, MessageState::Uncertain, None)
        .await
        .unwrap();
    assert_eq!(
        f.store.window(&a, None, 10).await.unwrap()[0].state,
        MessageState::Sent
    );
}

#[tokio::test]
async fn someone_elses_client_id_never_merges_with_ours() {
    let f = fixture();
    let a = direct("7");
    f.store
        .insert_outgoing(&a, 99, &text("Chào"), 500)
        .await
        .unwrap();
    let theirs = IncomingMessage {
        client_id: Some(99),
        ..message(&a, "5002", 501, "Chào")
    };
    f.store.apply(vec![theirs], None).await.unwrap();
    f.store
        .apply(vec![echo(&group("7"), "5003", 99, "Chào")], None)
        .await
        .unwrap();
    assert_eq!(f.store.window(&a, None, 10).await.unwrap().len(), 2);
}

#[tokio::test]
async fn interrupted_sends_become_uncertain_when_reopened() {
    let f = fixture();
    let a = direct("7");
    f.store
        .insert_outgoing(&a, 99, &text("Chào"), 500)
        .await
        .unwrap();
    f.store.close().await.unwrap();
    let store = im_store::Store::open(&f.folder.path().join("store.db"), &f.key).unwrap();
    assert_eq!(
        store.window(&a, None, 10).await.unwrap()[0].state,
        MessageState::Uncertain
    );
}

#[tokio::test]
async fn window_orders_by_time_then_arrival() {
    let f = fixture();
    let a = direct("7");
    let batch = vec![
        message(&a, "3", 30, "c"),
        message(&a, "1", 10, "a"),
        message(&a, "2", 10, "b"),
    ];
    f.store.apply(batch, None).await.unwrap();
    let bodies: Vec<_> = f
        .store
        .window(&a, None, 10)
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.body)
        .collect();
    assert_eq!(bodies, ["a", "b", "c"]);
}

#[tokio::test]
async fn window_pages_without_gap_or_overlap() {
    let f = fixture();
    let a = direct("7");
    // Many messages share a timestamp, which is where paging usually goes wrong.
    let batch = (0..10_000)
        .map(|n| message(&a, &(n + 1).to_string(), i64::from(n / 70), "x"))
        .collect();
    f.store.apply(batch, None).await.unwrap();

    let (mut seen, mut before) = (Vec::new(), None);
    loop {
        let page = f.store.window(&a, before, 50).await.unwrap();
        let Some(oldest) = page.first() else { break };
        before = Some((oldest.ts_ms, oldest.local_id));
        seen.splice(
            0..0,
            page.into_iter()
                .map(|r| r.server_id.unwrap().parse::<u32>().unwrap()),
        );
    }
    assert_eq!(seen, (1..=10_000).collect::<Vec<_>>());
}

#[tokio::test]
async fn conversations_show_the_latest_message_first() {
    let f = fixture();
    let batch = vec![
        message(&direct("7"), "1", 10, "cũ"),
        message(&group("9"), "2", 20, "nhóm"),
        message(&direct("7"), "3", 30, "mới"),
        message(&direct("7"), "4", 5, "đến muộn"),
    ];
    f.store.apply(batch, None).await.unwrap();
    f.store
        .upsert_people(vec![
            person(group("9"), "Nhóm Thử"),
            person(direct("8"), "Chưa nhắn"),
        ])
        .await
        .unwrap();

    let list = f.store.conversations().await.unwrap();
    assert_eq!(
        list.len(),
        2,
        "a contact without messages is not a conversation"
    );
    assert_eq!(
        (list[0].id.clone(), &*list[0].preview, list[0].last_ts_ms),
        (direct("7"), "mới", 30)
    );
    assert_eq!((&*list[1].title, &*list[1].preview), ("Nhóm Thử", "nhóm"));
    assert!(!list[1].preview_outgoing && !list[1].preview_sender.is_empty());

    f.store
        .insert_outgoing(&group("9"), 77, &text("của ta"), 40)
        .await
        .unwrap();
    let list = f.store.conversations().await.unwrap();
    assert_eq!(
        (&*list[0].preview, list[0].preview_outgoing),
        ("của ta", true)
    );
}

#[tokio::test]
async fn a_person_without_a_known_title_is_named_by_their_messages() {
    let f = fixture();
    f.store
        .apply(vec![message(&direct("7"), "1", 10, "a")], None)
        .await
        .unwrap();
    f.store
        .apply(vec![echo(&direct("8"), "2", 1, "b")], None)
        .await
        .unwrap();
    f.store
        .apply(vec![message(&group("9"), "3", 30, "c")], None)
        .await
        .unwrap();
    let title = |id| {
        let list = f.store.conversations();
        async move {
            list.await
                .unwrap()
                .into_iter()
                .find(|c| c.id == id)
                .unwrap()
                .title
        }
    };
    assert_eq!(title(direct("7")).await, "Đỗ Ngọc Ánh");
    assert_eq!(title(direct("8")).await, "", "our own name is not theirs");
    assert_eq!(
        title(group("9")).await,
        "",
        "a member's name is not the group's"
    );
}

#[tokio::test]
async fn unread_counts_only_new_live_messages_from_others() {
    let f = fixture();
    let a = direct("7");
    let old = IncomingMessage {
        live: false,
        ..message(&a, "1", 1, "lịch sử")
    };
    let new = message(&a, "2", 2, "mới");
    f.store
        .apply(
            vec![old, new.clone(), new, echo(&a, "3", 1, "của ta")],
            None,
        )
        .await
        .unwrap();
    let unread = || async { f.store.conversations().await.unwrap()[0].unread };
    assert_eq!(
        unread().await,
        0,
        "answering from another device means it was read"
    );

    f.store
        .apply(
            vec![message(&a, "4", 4, "x"), message(&a, "5", 5, "y")],
            None,
        )
        .await
        .unwrap();
    assert_eq!(unread().await, 2);
    // Only one of them was on the screen when somebody looked.
    let rows = f.store.window(&a, None, 9).await.unwrap();
    let shown = rows.iter().find(|row| row.body == "x").unwrap();
    f.store.mark_read(&a, Some(shown.local_id)).await.unwrap();
    assert_eq!(unread().await, 1);
    let latest = f.store.latest_incoming(&a, Some(shown.local_id)).await;
    assert_eq!(latest.unwrap().unwrap().body, "x");
    f.store.mark_read(&a, None).await.unwrap();
    assert_eq!(unread().await, 0);
}

#[tokio::test]
async fn unsupported_messages_keep_their_original() {
    let f = fixture();
    let a = direct("7");
    let photo = IncomingMessage {
        kind: MessageKind::Unsupported,
        raw: Some(r#"{"msgType":"chat.photo"}"#.into()),
        ..message(&a, "1", 1, "")
    };
    f.store.apply(vec![photo], None).await.unwrap();
    let row = f.store.window(&a, None, 1).await.unwrap().remove(0);
    assert_eq!(row.kind, MessageKind::Unsupported);
    assert_eq!(
        f.store.raw(row.local_id).await.unwrap().as_deref(),
        Some(r#"{"msgType":"chat.photo"}"#)
    );
}

#[tokio::test]
async fn cursors_are_saved_with_their_messages() {
    let f = fixture();
    f.store
        .apply(vec![message(&direct("7"), "1", 1, "a")], Some(cursor("50")))
        .await
        .unwrap();
    f.store.apply(vec![], Some(cursor("60"))).await.unwrap();
    f.store
        .apply(
            vec![],
            Some(Cursor {
                sub: 2,
                ..cursor("9")
            }),
        )
        .await
        .unwrap();
    assert_eq!(
        f.store.cursors().await.unwrap(),
        [
            cursor("60"),
            Cursor {
                sub: 2,
                ..cursor("9")
            }
        ]
    );
}

#[tokio::test]
async fn a_failed_batch_leaves_nothing_behind() {
    let f = fixture();
    let a = direct("7");
    f.store
        .apply(vec![message(&a, "1", 1, "a")], Some(cursor("50")))
        .await
        .unwrap();
    // An empty id identifies nothing and is refused; the good message before it must go too.
    let result = f
        .store
        .apply(
            vec![message(&a, "2", 2, "b"), message(&a, "", 3, "c")],
            Some(cursor("70")),
        )
        .await;
    assert!(result.is_err());
    assert_eq!(f.store.window(&a, None, 10).await.unwrap().len(), 1);
    assert_eq!(f.store.cursors().await.unwrap(), [cursor("50")]);
}

#[tokio::test]
async fn search_ignores_accents_and_case() {
    let f = fixture();
    let a = direct("7");
    let batch = vec![
        message(&a, "1", 1, "Đường Nguyễn Huệ đông quá"),
        message(&a, "2", 2, "không liên quan"),
        message(&a, "3", 3, "con đường khác"),
    ];
    f.store.apply(batch, None).await.unwrap();
    let found = |query: &'static str| {
        let rows = f.store.search(query, None, 10);
        async move {
            rows.await
                .unwrap()
                .into_iter()
                .map(|r| r.1.server_id.unwrap())
                .collect::<Vec<_>>()
        }
    };
    assert_eq!(found("duong").await, ["3", "1"], "newest first");
    assert_eq!(found("ĐƯỜNG hue").await, ["1"]);
    assert_eq!(found("ngu").await, ["1"], "a beginning is enough");
    // Decomposed letters, as macOS keyboards may produce them.
    assert_eq!(found("Nguye\u{302}\u{303}n").await, ["1"]);
}

#[tokio::test]
async fn search_survives_any_input() {
    let f = fixture();
    f.store
        .apply(vec![message(&direct("7"), "1", 1, "a OR b \"c\"")], None)
        .await
        .unwrap();
    for query in [
        "",
        "   ",
        "\"",
        "\"a\" OR *",
        "a*",
        "-a",
        "NEAR(",
        "a:b",
        "'; DROP TABLE messages; --",
        "\0",
        "👍",
    ] {
        f.store
            .search(query, None, 10)
            .await
            .unwrap_or_else(|e| panic!("{query:?}: {e}"));
    }
    assert_eq!(f.store.search("a or", None, 10).await.unwrap().len(), 1);
}

#[tokio::test]
async fn window_after_continues_towards_the_newest() {
    let f = fixture();
    let a = direct("7");
    let batch = (1..=200)
        .map(|n| message(&a, &n.to_string(), i64::from(n / 7), "x"))
        .collect();
    f.store.apply(batch, None).await.unwrap();
    let first = f.store.window(&a, None, 200).await.unwrap().remove(0);

    let (mut seen, mut after) = (vec![first.local_id], (first.ts_ms, first.local_id));
    loop {
        let page = f.store.window_after(&a, after, 30).await.unwrap();
        let Some(last) = page.last() else { break };
        after = (last.ts_ms, last.local_id);
        seen.extend(page.iter().map(|row| row.local_id));
    }
    assert_eq!(seen.len(), 200);
    assert!(seen.is_sorted_by(|a, b| a < b));
}

#[tokio::test]
async fn only_unsent_messages_can_be_retried() {
    let f = fixture();
    let a = direct("7");
    let id = f
        .store
        .insert_outgoing(&a, 1, &text("Chào"), 5)
        .await
        .unwrap();
    assert_eq!(
        f.store.retry(id, 2).await.unwrap(),
        None,
        "still being sent"
    );
    f.store
        .set_outgoing_state(1, MessageState::Failed, None)
        .await
        .unwrap();
    assert_eq!(
        f.store.retry(id, 2).await.unwrap(),
        Some((a.clone(), text("Chào")))
    );
    let row = f.store.window(&a, None, 1).await.unwrap().remove(0);
    assert_eq!((row.client_id, row.state), (Some(2), MessageState::Sending));

    f.store
        .set_outgoing_state(2, MessageState::Sent, Some("9"))
        .await
        .unwrap();
    assert_eq!(f.store.retry(id, 3).await.unwrap(), None, "it has arrived");
    f.store
        .apply(vec![message(&a, "10", 9, "của họ")], None)
        .await
        .unwrap();
    let theirs = f.store.window(&a, None, 1).await.unwrap()[0].local_id;
    assert_eq!(f.store.retry(theirs, 4).await.unwrap(), None);
}

#[tokio::test]
async fn interrupted_sends_can_be_marked_while_open() {
    let f = fixture();
    let a = direct("7");
    f.store
        .insert_outgoing(&a, 1, &text("Chào"), 5)
        .await
        .unwrap();
    f.store.interrupt_sends(vec![1]).await.unwrap();
    assert_eq!(
        f.store.window(&a, None, 1).await.unwrap()[0].state,
        MessageState::Uncertain
    );
}

/// The clock of this computer may be wrong in either direction; the server's decides.
#[tokio::test]
async fn confirmed_messages_take_the_servers_time() {
    for echo_first in [true, false] {
        let f = fixture();
        let a = direct("7");
        f.store
            .insert_outgoing(&a, 99, &text("của ta"), 9_000)
            .await
            .unwrap(); // Our clock is ahead.
        let steps = async |echo_now: bool| {
            if echo_now {
                f.store
                    .apply(vec![echo(&a, "1", 99, "của ta")], None)
                    .await
                    .unwrap() // At 500.
            } else {
                f.store
                    .set_outgoing_state(99, MessageState::Sent, Some("1"))
                    .await
                    .unwrap();
                vec![]
            }
        };
        steps(echo_first).await;
        let changed = steps(!echo_first).await;
        assert_eq!(
            changed.is_empty(),
            echo_first,
            "a change of time is a change"
        );
        f.store
            .apply(vec![message(&a, "2", 600, "trả lời")], None)
            .await
            .unwrap();

        let rows = f.store.window(&a, None, 10).await.unwrap();
        assert_eq!(
            rows.iter().map(|r| (&*r.body, r.ts_ms)).collect::<Vec<_>>(),
            [("của ta", 500), ("trả lời", 600)]
        );
        let summary = f.store.conversations().await.unwrap().remove(0);
        assert_eq!(
            (&*summary.preview, summary.last_ts_ms),
            ("trả lời", 600),
            "echo_first = {echo_first}"
        );
    }
}

#[tokio::test]
async fn a_message_that_moves_back_gives_way_to_a_newer_one() {
    let f = fixture();
    let a = direct("7");
    f.store
        .insert_outgoing(&a, 99, &text("của ta"), 9_000)
        .await
        .unwrap();
    f.store
        .apply(vec![message(&a, "2", 600, "của họ")], None)
        .await
        .unwrap();
    f.store
        .apply(vec![echo(&a, "1", 99, "của ta")], None)
        .await
        .unwrap();
    let summary = f.store.conversations().await.unwrap().remove(0);
    assert_eq!((&*summary.preview, summary.last_ts_ms), ("của họ", 600));
}

#[tokio::test]
async fn a_new_message_goes_to_the_bottom_even_if_our_clock_is_behind() {
    let f = fixture();
    let a = direct("7");
    f.store
        .apply(vec![message(&a, "1", 9_000, "của họ")], None)
        .await
        .unwrap();
    f.store
        .insert_outgoing(&a, 99, &text("của ta"), 5)
        .await
        .unwrap();
    let rows = f.store.window(&a, None, 10).await.unwrap();
    assert_eq!(rows.last().unwrap().body, "của ta");
    assert_eq!(f.store.conversations().await.unwrap()[0].preview, "của ta");
}

fn recall(target: &str, client_id: Option<u64>) -> IncomingMessage {
    let server_id = (!target.is_empty()).then(|| target.to_owned());
    IncomingMessage {
        recalls: Some(Recalled {
            server_id,
            client_id,
        }),
        ..message(&direct("7"), "900", 40, "")
    }
}

#[tokio::test]
async fn a_recalled_message_keeps_what_it_said() {
    let f = fixture();
    let a = direct("7");
    f.store
        .apply(
            vec![message(&a, "1", 10, "một"), message(&a, "2", 20, "hai")],
            None,
        )
        .await
        .unwrap();
    let unread = f.store.conversations().await.unwrap()[0].unread;

    let changed = f.store.apply(vec![recall("2", None)], None).await.unwrap();
    assert_eq!(changed, std::slice::from_ref(&a));
    let rows = f.store.window(&a, None, 10).await.unwrap();
    assert_eq!(rows.len(), 2, "the event itself is not a message");
    assert_eq!((&*rows[1].body, rows[1].recalled), ("hai", true));
    assert!(!rows[0].recalled);
    let summary = &f.store.conversations().await.unwrap()[0];
    assert!(summary.preview_recalled);
    assert_eq!(summary.unread, unread, "a recall is not news");

    // The queue repeats what was pushed.
    assert!(
        f.store
            .apply(vec![recall("2", None)], None)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_recall_may_name_only_the_senders_own_id() {
    let f = fixture();
    let a = direct("7");
    let theirs = IncomingMessage {
        client_id: Some(77),
        ..message(&a, "1", 10, "một")
    };
    f.store.apply(vec![theirs], None).await.unwrap();
    f.store
        .apply(vec![recall("", Some(77))], None)
        .await
        .unwrap();
    assert!(f.store.window(&a, None, 10).await.unwrap()[0].recalled);
}

#[tokio::test]
async fn a_recall_can_come_before_or_without_the_message() {
    let f = fixture();
    let a = direct("7");
    f.store.apply(vec![recall("5", None)], None).await.unwrap();
    let rows = f.store.window(&a, None, 10).await.unwrap();
    assert_eq!(
        (rows.len(), &*rows[0].body, rows[0].recalled),
        (1, "", true)
    );

    f.store
        .apply(vec![message(&a, "5", 30, "đến muộn")], None)
        .await
        .unwrap();
    let rows = f.store.window(&a, None, 10).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (&*rows[0].body, rows[0].recalled, rows[0].ts_ms),
        ("đến muộn", true, 30)
    );
}

#[tokio::test]
async fn a_recall_does_not_touch_someone_elses_message_with_the_same_client_id() {
    let f = fixture();
    let g = group("9");
    let from = |sender: &str, id: &str| IncomingMessage {
        client_id: Some(77),
        sender_id: sender.into(),
        ..message(&g, id, 10, sender)
    };
    f.store
        .apply(vec![from("a", "1"), from("b", "2")], None)
        .await
        .unwrap();
    let event = |server_id: Option<&str>| IncomingMessage {
        recalls: Some(Recalled {
            server_id: server_id.map(str::to_owned),
            client_id: Some(77),
        }),
        ..from("b", "900")
    };
    f.store.apply(vec![event(None)], None).await.unwrap();
    let recalled = async || {
        let rows = f.store.window(&g, None, 10).await.unwrap();
        rows.iter().map(|r| r.recalled).collect::<Vec<_>>()
    };
    assert_eq!(recalled().await, [false, true]);

    // A server id that names nothing we have is a gap, not one of these two.
    f.store.apply(vec![event(Some("5"))], None).await.unwrap();
    assert_eq!(recalled().await, [false, true, true]);
}

#[tokio::test]
async fn our_own_message_recalled_too_early_is_filled_in_when_it_comes() {
    let f = fixture();
    let a = direct("7");
    let early = IncomingMessage {
        outgoing: true,
        ..recall("5", None)
    };
    f.store.apply(vec![early], None).await.unwrap();
    f.store
        .apply(vec![echo(&a, "5", 88, "của ta")], None)
        .await
        .unwrap();
    let rows = f.store.window(&a, None, 10).await.unwrap();
    assert_eq!(
        (rows.len(), &*rows[0].body, rows[0].recalled),
        (1, "của ta", true)
    );
}

#[tokio::test]
async fn what_never_left_this_computer_has_failed() {
    let f = fixture();
    let a = direct("7");
    for id in 1..=3 {
        f.store
            .insert_outgoing(&a, id, &text("x"), 5)
            .await
            .unwrap();
    }
    f.store.interrupt_sends(vec![2]).await.unwrap();
    let rows = f.store.window(&a, None, 10).await.unwrap();
    assert_eq!(
        rows.iter().map(|r| r.state).collect::<Vec<_>>(),
        [
            MessageState::Failed,
            MessageState::Uncertain,
            MessageState::Failed
        ]
    );
}

#[tokio::test]
async fn contacts_are_sorted_by_given_name() {
    let f = fixture();
    let names = [
        ("1", "Trần Thị Yến"),
        ("2", "Đỗ Ngọc Ánh"),
        ("3", "đức"),
        ("4", "Lê An"),
    ];
    let titles = names.map(|(id, name)| person(direct(id), name));
    f.store.upsert_people(titles.into()).await.unwrap();
    let contacts = f.store.contacts().await.unwrap();
    let order: Vec<_> = contacts.iter().map(|c| &*c.name).collect();
    assert_eq!(order, ["Lê An", "Đỗ Ngọc Ánh", "đức", "Trần Thị Yến"]);
    assert!(f.store.conversations().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_message_without_a_number_of_the_server_comes_only_once() {
    let f = fixture();
    let a = direct("7");
    let numbered = |server_id: &str, client_id, body: &str| IncomingMessage {
        client_id: Some(client_id),
        ..message(&a, server_id, 5, body)
    };
    let known = vec![numbered("1", 70, "một")];
    f.store.apply(known, None).await.unwrap();
    let old = || vec![numbered("c70", 70, "một"), numbered("c71", 71, "hai")];
    f.store.apply(old(), None).await.unwrap();
    f.store.apply(old(), None).await.unwrap();
    let rows = f.store.window(&a, None, 9).await.unwrap();
    let texts: Vec<_> = rows
        .iter()
        .map(|row| (&*row.body, row.is_at_server()))
        .collect();
    assert_eq!(texts, [("một", true), ("hai", false)]);
}

#[tokio::test]
async fn a_sealed_message_that_is_sent_again_takes_the_place_of_the_first() {
    let f = fixture();
    let a = direct("1000002");
    let sealed = IncomingMessage {
        client_id: Some(77),
        kind: MessageKind::Unsupported,
        raw: Some("{}".into()),
        ..message(&a, "1", 10, END_TO_END)
    };
    let again = |id: &str, client_id| IncomingMessage {
        client_id: Some(client_id),
        ..message(&a, id, 30, "bí mật")
    };
    let later = message(&a, "2", 20, "sau");
    f.store.apply(vec![sealed, later], None).await.unwrap();
    let changed = f.store.apply(vec![again("3", 77)], None).await.unwrap();
    assert_eq!(changed, std::slice::from_ref(&a));
    let rows = f.store.window(&a, None, 10).await.unwrap();
    let seen: Vec<_> = rows.iter().map(|row| (&*row.body, row.ts_ms)).collect();
    assert_eq!(seen, [("bí mật", 10), ("sau", 20)]);
    assert_eq!(f.store.conversations().await.unwrap()[0].unread, 2);
    // One that was read already is not touched, and neither is that of somebody else.
    f.store.apply(vec![again("4", 77)], None).await.unwrap();
    f.store.apply(vec![again("5", 78)], None).await.unwrap();
    assert_eq!(f.store.window(&a, None, 10).await.unwrap().len(), 4);
}
