//! Conversations that are hidden, and messages that go away by themselves.

mod common;

use common::{direct, echo, fixture, group, message, text};
use im_model::{Arrangement, ConversationId, Hidden, MessageState, Reached};
use im_store::{IncomingMessage, Progress, Receipt, Store};

const DAY_MS: i64 = 24 * 3600 * 1000;
/// Far from now, so that nothing ends while a test runs.
const LATER_MS: i64 = 4_000_000_000_000;

fn hiding(conversations: Vec<ConversationId>, pin: &str) -> Arrangement {
    Arrangement {
        hidden: Some(Hidden {
            pin: pin.into(),
            conversations,
        }),
        ..Arrangement::default()
    }
}

fn living(id: &ConversationId, lifetime_ms: i64) -> Arrangement {
    Arrangement {
        lifetimes: Some(vec![(id.clone(), lifetime_ms)]),
        ..Arrangement::default()
    }
}

fn for_a_day(message: IncomingMessage) -> IncomingMessage {
    IncomingMessage {
        lifetime_ms: DAY_MS,
        ..message
    }
}

async fn words(store: &Store, id: &ConversationId) -> Vec<String> {
    let rows = store.window(id, None, 50).await.unwrap();
    rows.into_iter().map(|row| row.body).collect()
}

#[tokio::test]
async fn what_is_hidden_is_only_found_by_those_who_look_inside() {
    let f = fixture();
    let (a, b) = (direct("7"), direct("8"));
    let news = vec![message(&a, "1", 1, "kín"), message(&b, "2", 2, "kín")];
    f.store.apply(news, None).await.unwrap();
    f.store
        .arrange(hiding(vec![a.clone()], "digest"))
        .await
        .unwrap();
    let list = f.store.conversations().await.unwrap();
    let hidden: Vec<_> = list.iter().map(|c| (&c.id, c.hidden)).collect();
    assert_eq!(hidden, [(&b, false), (&a, true)]);
    assert_eq!(f.store.hidden_pin().await.unwrap(), "digest");

    let everywhere = f.store.search("kin", None, 10).await.unwrap();
    assert_eq!(
        everywhere.iter().map(|(id, _)| id).collect::<Vec<_>>(),
        [&b]
    );
    let inside = f.store.search("kin", Some(&a), 10).await.unwrap();
    assert_eq!(inside.len(), 1);

    f.store.arrange(Arrangement::default()).await.unwrap();
    assert!(f.store.conversations().await.unwrap()[1].hidden);
    f.store.arrange(hiding(vec![], "")).await.unwrap();
    assert!(!f.store.conversations().await.unwrap()[1].hidden);
    assert_eq!(f.store.hidden_pin().await.unwrap(), "");
}

#[tokio::test]
async fn a_message_with_a_lifetime_goes_when_it_is_over() {
    let f = fixture();
    let a = direct("7");
    let news = vec![
        message(&a, "1", LATER_MS, "ở lại"),
        for_a_day(message(&a, "2", LATER_MS + 1, "đi")),
    ];
    f.store.apply(news.clone(), None).await.unwrap();
    let rows = f.store.window(&a, None, 50).await.unwrap();
    let ends: Vec<_> = rows.iter().map(|row| row.expires_ms).collect();
    let end = LATER_MS + 1 + DAY_MS;
    assert_eq!(ends, [0, end]);
    assert_eq!(f.store.next_expiry().await.unwrap(), Some(end));

    assert!(f.store.expire(end - 1).await.unwrap().is_empty());
    assert_eq!(f.store.expire(end).await.unwrap(), std::slice::from_ref(&a));
    assert_eq!(words(&f.store, &a).await, ["ở lại"]);
    let summary = f.store.conversations().await.unwrap().remove(0);
    assert_eq!((&*summary.preview, summary.unread), ("ở lại", 1));
    assert!(f.store.search("di", None, 10).await.unwrap().is_empty());
    assert_eq!(f.store.next_expiry().await.unwrap(), None);
}

#[tokio::test]
async fn what_is_already_over_does_not_come_back() {
    let f = fixture();
    let a = direct("7");
    let old = for_a_day(message(&a, "1", 1_000, "đã hết"));
    let changed = f.store.apply(vec![old], None).await.unwrap();
    assert!(changed.is_empty());
    assert!(words(&f.store, &a).await.is_empty());
}

#[tokio::test]
async fn our_own_messages_live_as_long_as_the_conversation_says() {
    let f = fixture();
    let a = direct("7");
    let send = async |client_id, body: &str| {
        let content = text(body);
        let row = f.store.insert_outgoing(&a, client_id, &content, LATER_MS);
        let (_, row) = f.store.message(row.await.unwrap()).await.unwrap().unwrap();
        row
    };
    assert_eq!(send(1, "trước").await.expires_ms, 0);
    f.store.arrange(living(&a, DAY_MS)).await.unwrap();
    let list = f.store.conversations().await.unwrap();
    assert_eq!(list[0].lifetime_ms, DAY_MS);
    let sent = send(2, "sau").await;
    assert_eq!(sent.expires_ms, sent.ts_ms + DAY_MS);

    // The server's copy knows the time better.
    let copy = IncomingMessage {
        ts_ms: LATER_MS + 500,
        ..for_a_day(echo(&a, "9", 2, "sau"))
    };
    f.store.apply(vec![copy], None).await.unwrap();
    let rows = f.store.window(&a, None, 50).await.unwrap();
    assert_eq!(rows[1].expires_ms, LATER_MS + 500 + DAY_MS);

    f.store.arrange(living(&direct("8"), DAY_MS)).await.unwrap();
    assert_eq!(f.store.conversations().await.unwrap()[0].lifetime_ms, 0);
}

#[tokio::test]
async fn a_text_for_later_is_never_nowhere() {
    let f = fixture();
    let a = direct("7");
    f.store.add_later(&a, 1_000, text("sau")).await.unwrap();
    let id = f.store.later(&a).await.unwrap()[0].id;
    let moved = f.store.move_later(id, 5, 2_000).await.unwrap();
    let (to, row) = moved.unwrap();
    assert_eq!(to, a);
    assert!(f.store.later(&a).await.unwrap().is_empty());
    // Should nobody get to sending it, it stands there and says so.
    let (_, message) = f.store.message(row).await.unwrap().unwrap();
    assert_eq!(
        (&*message.body, message.state),
        ("sau", MessageState::Failed)
    );
    assert_eq!(f.store.move_later(id, 6, 2_000).await.unwrap(), None);
    let (_, content) = f.store.retry(row, 7).await.unwrap().unwrap();
    assert_eq!(content.body, "sau");
}

#[tokio::test]
async fn a_group_remembers_who_has_seen_how_much() {
    let f = fixture();
    let g = group("9");
    let ours = |id: &str, ts_ms| {
        let mut ours = message(&g, id, ts_ms, "chào");
        ours.outgoing = true;
        ours
    };
    let news = vec![ours("1", 100), message(&g, "2", 200, "ừ"), ours("3", 300)];
    f.store.apply(news, None).await.unwrap();
    let seen = |people: &[&str], id: &str| Receipt {
        conversation: g.clone(),
        progress: Progress::Seen,
        people: people.iter().map(|id| (*id).to_owned()).collect(),
        server_id: Some(id.into()),
        ts_ms: None,
    };
    let by = async || {
        let rows = f.store.window(&g, None, 9).await.unwrap();
        let by = rows.into_iter().map(|row| (row.reached, row.seen_by));
        by.collect::<Vec<_>>()
    };
    let some = |people: &[&str]| people.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
    let news = vec![seen(&["7", "8"], "2"), seen(&["7"], "3"), seen(&["7"], "1")];
    assert_eq!(f.store.apply_receipts(news).await.unwrap(), vec![g.clone()]);
    assert_eq!(
        by().await,
        [
            (Reached::Eyes, some(&["7", "8"])),
            // Nobody needs to know who has seen what others wrote.
            (Reached::Server, vec![]),
            (Reached::Eyes, some(&["7"])),
        ]
    );
    let again = vec![seen(&["7"], "3")];
    assert!(f.store.apply_receipts(again).await.unwrap().is_empty());
    f.store.close().await.unwrap();
    let path = f.folder.path().join("store.db");
    im_store::testing::back_to_version_9(&path, &f.key);
    let store = Store::open(&path, &f.key).unwrap();
    for value in ["một", "hai"] {
        store.keep("x", value).await.unwrap();
    }
    assert_eq!(store.kept("x").await.unwrap().as_deref(), Some("hai"));
    assert_eq!(store.kept("y").await.unwrap(), None);
    let rows = store.window(&g, None, 9).await.unwrap();
    assert!(rows.iter().all(|row| row.seen_by.is_empty()));
}

#[tokio::test]
async fn an_older_database_learns_about_both() {
    let f = fixture();
    let a = direct("7");
    let news = vec![message(&a, "1", 1, "cũ")];
    f.store.apply(news, None).await.unwrap();
    f.store.close().await.unwrap();
    let path = f.folder.path().join("store.db");
    im_store::testing::back_to_version_8(&path, &f.key);
    let store = Store::open(&path, &f.key).unwrap();
    let summary = store.conversations().await.unwrap().remove(0);
    assert_eq!((summary.hidden, summary.lifetime_ms), (false, 0));
    assert_eq!(store.hidden_pin().await.unwrap(), "");
}
