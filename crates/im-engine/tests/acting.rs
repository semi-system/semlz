//! Answering, reacting to and removing messages.

mod common;

use std::sync::Arc;

use common::{ANH, World, wait, with};
use im_model::{AccountId, ErrorCode, MessageKind, MessageRow, MessageState};
use serde_json::json;

const ME: &str = "1000001";

fn rows(world: &World, account: AccountId) -> Arc<Vec<MessageRow>> {
    world.engine().message_window(&account, &with(ANH))
}

/// Someone has written, and the message is on screen.
fn written_to(world: &World, text: &str) -> (AccountId, String) {
    let account = world.sign_in(ME);
    world.open(account, &with(ANH));
    let id = world.server.push(ME, ANH, text);
    wait("the message", || !rows(world, account).is_empty());
    (account, id)
}

fn count(world: &World, path: &str) -> usize {
    let requests = world.server.requests();
    requests.iter().filter(|r| r.path == path).count()
}

#[test]
fn a_reply_carries_the_original() {
    let world = World::new();
    let (account, id) = written_to(&world, "Mấy giờ?");
    let original = rows(&world, account)[0].local_id;
    let reply =
        world
            .engine()
            .send_text(&account, &with(ANH), "3 giờ".into(), Some(original), vec![]);
    world.answer(reply).unwrap();
    let quote = rows(&world, account)[1].quote.clone().unwrap();
    assert_eq!((&*quote.server_id, &*quote.text), (&*id, "Mấy giờ?"));
    assert_eq!(&*quote.sender_name, "Đỗ Ngọc Ánh");
    wait("the answer", || {
        rows(&world, account)[1].state == MessageState::Sent
    });

    let requests = world.server.requests();
    let sent = requests
        .iter()
        .find(|r| r.path == "/api/message/quote")
        .unwrap();
    assert_eq!(sent.body["qmsgOwner"], json!(1_000_002));
    assert_eq!(sent.body["qmsgId"], json!(id.parse::<u64>().unwrap()));
    assert_ne!(sent.body["qmsgTs"], json!(0));
    assert_eq!(
        rows(&world, account).len(),
        2,
        "the echo is not a third message"
    );
}

#[test]
fn a_reply_to_oneself_names_oneself() {
    let world = World::new();
    let account = world.sign_in(ME);
    world.open(account, &with(ANH));
    world
        .answer(
            world
                .engine()
                .send_text(&account, &with(ANH), "một".into(), None, vec![]),
        )
        .unwrap();
    wait("the answer", || {
        rows(&world, account)[0].state == MessageState::Sent
    });
    let first = rows(&world, account)[0].local_id;
    world
        .answer(
            world
                .engine()
                .send_text(&account, &with(ANH), "hai".into(), Some(first), vec![]),
        )
        .unwrap();
    wait("the reply", || count(&world, "/api/message/quote") == 1);
    let requests = world.server.requests();
    let sent = requests
        .iter()
        .find(|r| r.path == "/api/message/quote")
        .unwrap();
    assert_eq!(sent.body["qmsgOwner"], json!(1_000_001));
}

#[test]
fn a_failed_reply_is_retried_as_a_reply() {
    let world = World::new();
    let (account, _) = written_to(&world, "Mấy giờ?");
    let original = rows(&world, account)[0].local_id;
    world.server.refuse_messages(ME, Some(1));
    let reply =
        world
            .engine()
            .send_text(&account, &with(ANH), "3 giờ".into(), Some(original), vec![]);
    world.answer(reply).unwrap();
    wait("the refusal", || {
        rows(&world, account)[1].state == MessageState::Failed
    });
    world.server.refuse_messages(ME, None);
    let id = rows(&world, account)[1].local_id;
    world
        .answer(world.engine().retry_send(&account, id))
        .unwrap();
    wait("success", || {
        rows(&world, account)[1].state == MessageState::Sent
    });
    assert_eq!(count(&world, "/api/message/quote"), 2);
    assert_eq!(count(&world, "/api/message/sms"), 0);
}

#[test]
fn only_messages_of_this_conversation_can_be_answered() {
    let world = World::new();
    let (account, _) = written_to(&world, "Mấy giờ?");
    let original = rows(&world, account)[0].local_id;
    for (to, message) in [(with("1000003"), original), (with(ANH), 999)] {
        let reply = world
            .engine()
            .send_text(&account, &to, "x".into(), Some(message), vec![]);
        assert_eq!(world.answer(reply), Err(ErrorCode::NotFound));
    }
    assert!(world.server.sent_by(ME).is_empty());
}

#[test]
fn a_recalled_message_is_marked_after_the_server_agreed() {
    let world = World::new();
    let account = world.sign_in(ME);
    world.open(account, &with(ANH));
    world
        .answer(
            world
                .engine()
                .send_text(&account, &with(ANH), "lỡ".into(), None, vec![]),
        )
        .unwrap();
    wait("the answer", || {
        rows(&world, account)[0].state == MessageState::Sent
    });
    let id = rows(&world, account)[0].local_id;

    world.server.refuse_messages(ME, Some(1));
    assert_eq!(
        world.answer(world.engine().recall(&account, vec![id])),
        Err(ErrorCode::Rejected)
    );
    assert!(
        !rows(&world, account)[0].recalled,
        "a refused recall changes nothing"
    );

    world.server.refuse_messages(ME, None);
    world
        .answer(world.engine().recall(&account, vec![id]))
        .unwrap();
    let row = rows(&world, account)[0].clone();
    assert_eq!((row.recalled, &*row.body), (true, "lỡ"));
    assert_eq!(rows(&world, account).len(), 1);
}

#[test]
fn several_messages_are_recalled_together() {
    let world = World::new();
    let (account, _) = written_to(&world, "của người khác");
    for text in ["một", "hai"] {
        let sent = world
            .engine()
            .send_text(&account, &with(ANH), text.into(), None, vec![]);
        world.answer(sent).unwrap();
    }
    wait("the answers", || {
        let rows = rows(&world, account);
        rows.len() == 3 && rows[1..].iter().all(|row| row.state == MessageState::Sent)
    });
    // One of them is not ours. The others go all the same.
    let ids: Vec<_> = rows(&world, account)
        .iter()
        .map(|row| row.local_id)
        .collect();
    assert_eq!(
        world.answer(world.engine().recall(&account, ids)),
        Err(ErrorCode::Rejected)
    );
    let recalled: Vec<_> = rows(&world, account)
        .iter()
        .map(|row| row.recalled)
        .collect();
    assert_eq!(recalled, [false, true, true]);
    assert_eq!(count(&world, "/api/message/multi_undo"), 1);
    assert_eq!(count(&world, "/api/message/undo"), 0);
}

#[test]
fn only_our_own_messages_can_be_recalled() {
    let world = World::new();
    let (account, _) = written_to(&world, "của người khác");
    let id = rows(&world, account)[0].local_id;
    assert_eq!(
        world.answer(world.engine().recall(&account, vec![id])),
        Err(ErrorCode::Rejected)
    );
    assert_eq!(count(&world, "/api/message/undo"), 0);
}

#[test]
fn a_hidden_message_does_not_come_back() {
    let mut world = World::new();
    let (account, _) = written_to(&world, "xóa");
    world.server.push(ME, ANH, "giữ");
    wait("the second", || rows(&world, account).len() == 2);
    let id = rows(&world, account)[0].local_id;

    world.server.refuse_messages(ME, Some(1));
    assert_eq!(
        world.answer(world.engine().hide(&account, vec![id])),
        Err(ErrorCode::Rejected)
    );
    assert_eq!(rows(&world, account).len(), 2);

    world.server.refuse_messages(ME, None);
    world
        .answer(world.engine().hide(&account, vec![id]))
        .unwrap();
    let seen = |rows: &[MessageRow]| {
        let left = rows.iter().filter(|row| !row.removed);
        left.map(|row| row.body.clone()).collect::<Vec<_>>()
    };
    assert_eq!(seen(&rows(&world, account)), ["giữ"]);
    world.server.preload(ME, true);
    world.restart();
    wait("the connection", || world.server.queue_reads(ME) > 1);
    assert_eq!(seen(&world.open(account, &with(ANH))), ["giữ"]);
    // It is only marked, and can be brought back.
    world
        .answer(world.engine().bring_back(&account, vec![id]))
        .unwrap();
    assert_eq!(seen(&rows(&world, account)), ["xóa", "giữ"]);
    assert_eq!(
        world.answer(world.engine().bring_back(&account, vec![id])),
        Err(ErrorCode::NotFound)
    );
}

#[test]
fn a_message_that_was_never_sent_is_removed_without_asking() {
    let world = World::new();
    let account = world.sign_in(ME);
    world.open(account, &with(ANH));
    world.server.refuse_messages(ME, Some(1));
    world
        .answer(
            world
                .engine()
                .send_text(&account, &with(ANH), "x".into(), None, vec![]),
        )
        .unwrap();
    wait("the refusal", || {
        rows(&world, account)[0].state == MessageState::Failed
    });
    let id = rows(&world, account)[0].local_id;
    world
        .answer(world.engine().hide(&account, vec![id]))
        .unwrap();
    assert!(rows(&world, account).iter().all(|row| row.removed));
    assert_eq!(count(&world, "/api/message/delete"), 0);
}

#[test]
fn reactions_go_out_and_come_in() {
    let world = World::new();
    let (account, id) = written_to(&world, "vui không");
    let local = rows(&world, account)[0].local_id;
    world
        .answer(world.engine().react(&account, local, "/-heart"))
        .unwrap();
    let shown = |icon: &str| {
        let row = rows(&world, account)[0].clone();
        row.reactions
            .iter()
            .find(|r| r.icon == icon)
            .map(|r| (r.count, r.mine))
    };
    assert_eq!(
        shown("/-heart"),
        Some((1, true)),
        "at the latest with the answer"
    );
    world.server.react(ME, ANH, &id, "/-heart");
    wait("theirs", || shown("/-heart") == Some((2, true)));
    world
        .answer(world.engine().react(&account, local, ""))
        .unwrap();
    assert_eq!(shown("/-heart"), Some((1, false)));
    world.server.react(ME, ANH, &id, "");
    wait("nothing", || rows(&world, account)[0].reactions.is_empty());

    world.server.refuse_messages(ME, Some(1));
    let refused = world.engine().react(&account, local, "/-heart");
    assert_eq!(world.answer(refused), Err(ErrorCode::Rejected));
    assert!(rows(&world, account)[0].reactions.is_empty());
}

#[test]
fn nothing_can_be_done_without_a_session() {
    let world = World::new();
    let (account, _) = written_to(&world, "x");
    let id = rows(&world, account)[0].local_id;
    world.answer(world.engine().sign_out(&account)).unwrap();
    let engine = world.engine();
    for request in [
        engine.react(&account, id, "/-heart"),
        engine.recall(&account, vec![id]),
        engine.hide(&account, vec![id]),
    ] {
        assert_eq!(world.answer(request), Err(ErrorCode::SessionExpired));
    }
}

#[test]
fn pictures_arrive_as_pictures() {
    let world = World::new();
    let account = world.sign_in(ME);
    world.open(account, &with(ANH));
    let photo = json!({"href": "https://p.zdn.vn/a.jpg", "title": ""});
    world.server.push_other(ME, ANH, "chat.photo", photo);
    wait("the picture", || !rows(&world, account).is_empty());
    assert_eq!(rows(&world, account)[0].kind, MessageKind::Photo);
    let list = world.engine().conversations(&account);
    assert_eq!(
        (&*list[0].preview, list[0].preview_kind),
        ("", MessageKind::Photo)
    );
}

#[test]
fn both_sides_know_what_has_been_seen() {
    let world = World::new();
    let (account, id) = written_to(&world, "Mấy giờ?");
    let engine = world.engine();
    for tell in [false, true, true] {
        world
            .answer(engine.mark_read(&account, &with(ANH), tell))
            .unwrap();
    }
    assert_eq!(
        count(&world, "/api/message/seenv2"),
        1,
        "once, and only if wanted"
    );
    let requests = world.server.requests();
    let told = requests
        .iter()
        .find(|r| r.path.ends_with("seenv2"))
        .unwrap();
    assert!(told.body["msgInfos"].as_str().unwrap().contains(&id));

    world
        .answer(engine.send_text(&account, &with(ANH), "3 giờ".into(), None, vec![]))
        .unwrap();
    let ours = || {
        rows(&world, account)
            .iter()
            .find(|row| row.outgoing)
            .cloned()
            .unwrap()
    };
    wait("the answer", || {
        ours().state == MessageState::Sent && ours().server_id.is_some()
    });
    assert_eq!(ours().reached, im_model::Reached::Server);
    world.server.see(ME, ANH, &ours().server_id.unwrap());
    wait("their eyes", || ours().reached == im_model::Reached::Eyes);
}

#[test]
fn writing_is_noticed_and_told() {
    let world = World::new();
    let (account, _) = written_to(&world, "x");
    let engine = world.engine();
    engine.take_changes();
    world.server.write_slowly(ME, ANH, None);
    wait("the notice", || {
        engine
            .take_changes()
            .contains(&im_engine::Change::Typing(account, with(ANH), ANH.into()))
    });
    world
        .answer(engine.tell_typing(&account, &with(ANH)))
        .unwrap();
    assert_eq!(count(&world, "/api/message/typing"), 1);
}
