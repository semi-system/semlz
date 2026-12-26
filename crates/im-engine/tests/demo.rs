use std::sync::Arc;

use im_engine::{Change, Engine, PAGE_SIZE, WINDOW_MAX, Waker};
use im_model::{AccountId, ConversationId, ErrorCode};

struct NoWaker;

impl Waker for NoWaker {
    fn wake(&self) {}
}

fn engine(conversations: usize, messages: usize) -> Engine {
    Engine::demo(Arc::new(NoWaker), conversations, messages)
}

fn first_conversation(engine: &Engine) -> (AccountId, ConversationId) {
    let account = engine.accounts()[0];
    (account, engine.conversations(&account)[0].id.clone())
}

#[test]
fn demo_data_is_deterministic() {
    let (a, b) = (engine(100, 500), engine(100, 500));
    let (account, conversation) = first_conversation(&a);

    assert_eq!(a.accounts(), b.accounts());
    assert_eq!(a.conversations(&account).len(), 100);
    assert_eq!(a.conversations(&account), b.conversations(&account));

    a.open_conversation(&account, &conversation);
    b.open_conversation(&account, &conversation);
    assert_eq!(
        a.message_window(&account, &conversation),
        b.message_window(&account, &conversation)
    );
}

#[test]
fn conversations_are_newest_first() {
    let engine = engine(100, 10);
    let list = engine.conversations(&engine.accounts()[0]);

    assert!(list.is_sorted_by(|a, b| a.last_ts_ms >= b.last_ts_ms));
}

#[test]
fn open_returns_newest_page() {
    let engine = engine(3, 1_000);
    let (account, conversation) = first_conversation(&engine);

    let request = engine.open_conversation(&account, &conversation);
    let window = engine.message_window(&account, &conversation);

    assert_eq!(window.len(), PAGE_SIZE);
    assert_eq!(PAGE_SIZE, 50);
    assert!(window.is_sorted_by(|a, b| a.ts_ms < b.ts_ms));
    let summary = &engine.conversations(&account)[0];
    assert_eq!(window.last().unwrap().ts_ms, summary.last_ts_ms);
    assert_eq!(window.last().unwrap().body, summary.preview);
    assert_eq!(
        engine.take_changes(),
        vec![
            Change::Messages(account, conversation),
            Change::CommandDone {
                request,
                result: Ok(())
            },
        ]
    );
}

#[test]
fn load_older_never_exceeds_window_and_has_no_gap() {
    let engine = engine(3, 1_000);
    let (account, conversation) = first_conversation(&engine);
    engine.open_conversation(&account, &conversation);

    for _ in 0..10 {
        let before = engine.message_window(&account, &conversation);
        engine.load_older(&account, &conversation);
        let after = engine.message_window(&account, &conversation);

        assert!(after.len() <= WINDOW_MAX);
        let joint = after.iter().position(|m| m.local_id == before[0].local_id);
        assert_eq!(joint, Some(PAGE_SIZE));
        assert!(after.windows(2).all(|w| w[1].local_id == w[0].local_id + 1));
    }
    assert_eq!(WINDOW_MAX, 200);
}

#[test]
fn load_older_reaches_first_message_and_stops() {
    let engine = engine(1, 120);
    let (account, conversation) = first_conversation(&engine);
    engine.open_conversation(&account, &conversation);

    for _ in 0..5 {
        engine.load_older(&account, &conversation);
    }

    let window = engine.message_window(&account, &conversation);
    assert_eq!(window.len(), 120);
    assert_eq!(window[0].local_id, 0);
}

#[test]
fn reopening_returns_to_the_newest_page() {
    let engine = engine(1, 1_000);
    let (account, conversation) = first_conversation(&engine);
    engine.open_conversation(&account, &conversation);
    let newest = engine.message_window(&account, &conversation);
    for _ in 0..6 {
        engine.load_older(&account, &conversation);
    }

    engine.open_conversation(&account, &conversation);

    assert_eq!(engine.message_window(&account, &conversation), newest);
}

#[test]
fn unknown_account_or_conversation_returns_empty_and_not_found() {
    let engine = engine(3, 10);
    let (account, conversation) = first_conversation(&engine);
    let stranger = AccountId::random();

    assert!(engine.conversations(&stranger).is_empty());
    assert!(engine.message_window(&stranger, &conversation).is_empty());
    let request = engine.open_conversation(&stranger, &conversation);
    let not_found = |request| Change::CommandDone {
        request,
        result: Err(ErrorCode::NotFound),
    };
    assert_eq!(engine.take_changes(), vec![not_found(request)]);

    // Loading more of a conversation that was never opened is a caller mistake, not a crash.
    let request = engine.load_older(&account, &conversation);
    assert_eq!(engine.take_changes(), vec![not_found(request)]);
}

#[test]
fn load_newer_walks_back_to_the_newest_message() {
    let engine = engine(1, 1_000);
    let (account, conversation) = first_conversation(&engine);
    engine.open_conversation(&account, &conversation);
    for _ in 0..8 {
        engine.load_older(&account, &conversation);
    }

    for _ in 0..8 {
        let before = engine.message_window(&account, &conversation);
        engine.load_newer(&account, &conversation);
        let after = engine.message_window(&account, &conversation);

        assert!(after.len() <= WINDOW_MAX);
        assert!(after.windows(2).all(|w| w[1].local_id == w[0].local_id + 1));
        assert!(
            after
                .iter()
                .any(|m| m.local_id == before.last().unwrap().local_id)
        );
    }

    let window = engine.message_window(&account, &conversation);
    assert_eq!(window.last().unwrap().local_id, 999);
}

#[test]
fn opening_always_announces_the_messages() {
    let engine = engine(1, 1_000);
    let (account, conversation) = first_conversation(&engine);
    engine.open_conversation(&account, &conversation);
    engine.take_changes();

    // The window does not move, but whoever opens it has no rows yet.
    engine.open_conversation(&account, &conversation);

    let messages = Change::Messages(account, conversation);
    assert!(engine.take_changes().contains(&messages));
}
