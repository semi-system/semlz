mod common;

use std::time::{Duration, Instant};

use common::{ANH, World, bodies, wait, with};
use im_engine::Change;
use im_model::{ErrorCode, MessageState, Style};

fn state(world: &World, account: im_model::AccountId, row: usize) -> MessageState {
    world.engine().message_window(&account, &with(ANH))[row].state
}

#[test]
fn a_message_is_visible_before_the_server_answers() {
    let world = World::new();
    let account = world.sign_in("1000001");
    world.open(account, &with(ANH));
    let delay = Duration::from_secs(2);
    world.server.delay_replies("1000001", delay);
    let start = Instant::now();
    world
        .answer(
            world
                .engine()
                .send_text(&account, &with(ANH), "Chào Ánh".into(), None, vec![]),
        )
        .unwrap();

    let rows = world.engine().message_window(&account, &with(ANH));
    assert_eq!(bodies(&rows), ["Chào Ánh"]);
    // Its state is not checked here: the server's own copy may confirm it at any moment.
    assert!(start.elapsed() < delay, "{:?}", start.elapsed());
    assert_eq!(
        world.engine().conversations(&account)[0].preview,
        "Chào Ánh"
    );
    wait("the answer", || {
        state(&world, account, 0) == MessageState::Sent
    });
    assert_eq!(
        world.engine().message_window(&account, &with(ANH)).len(),
        1,
        "the echo is not a second message"
    );
}

#[test]
fn once_a_send_is_answered_the_message_is_in_the_window() {
    let world = World::new();
    let account = world.sign_in("1000001");
    world.open(account, &with(ANH));
    for n in 1..=60 {
        let text = format!("dòng {n}");
        let request = world
            .engine()
            .send_text(&account, &with(ANH), text, None, vec![]);
        let answer = Change::CommandDone {
            request,
            result: Ok(()),
        };
        // Looks without a pause, because the time between the two can be very short.
        let start = Instant::now();
        while !world.engine().take_changes().contains(&answer) {
            assert!(start.elapsed() < Duration::from_secs(20), "no answer");
        }
        let rows = world.engine().message_window(&account, &with(ANH));
        assert_eq!(rows.len(), n);
    }
}

#[test]
fn messages_arrive_in_the_order_they_were_typed() {
    let world = World::new();
    let account = world.sign_in("1000001");
    let texts: Vec<_> = (0..30).map(|n| format!("dòng {n}")).collect();
    for text in &texts {
        world
            .engine()
            .send_text(&account, &with(ANH), text.clone(), None, vec![]);
    }
    wait("all to be sent", || {
        world.server.sent_by("1000001").len() == 30
    });
    assert_eq!(world.server.sent_by("1000001"), texts);
    wait("all to be confirmed", || {
        let rows = world.open(account, &with(ANH));
        rows.len() == 30 && rows.iter().all(|row| row.state == MessageState::Sent)
    });
    assert_eq!(bodies(&world.open(account, &with(ANH))), texts);
}

#[test]
fn a_refused_message_can_be_sent_again() {
    let world = World::new();
    let account = world.sign_in("1000001");
    world.open(account, &with(ANH));
    world.server.refuse_messages("1000001", Some(1));
    world
        .answer(
            world
                .engine()
                .send_text(&account, &with(ANH), "x".into(), None, vec![]),
        )
        .unwrap();
    wait("the refusal", || {
        state(&world, account, 0) == MessageState::Failed
    });

    world.server.refuse_messages("1000001", None);
    let id = world.engine().message_window(&account, &with(ANH))[0].local_id;
    world
        .answer(world.engine().retry_send(&account, id))
        .unwrap();
    wait("success", || {
        state(&world, account, 0) == MessageState::Sent
    });
    assert_eq!(world.engine().message_window(&account, &with(ANH)).len(), 1);
    assert_eq!(
        world.answer(world.engine().retry_send(&account, id)),
        Err(ErrorCode::NotFound)
    );
}

#[test]
fn an_unclear_result_is_not_resent_and_settled_by_the_echo() {
    let world = World::new();
    let account = world.sign_in("1000001");
    world.open(account, &with(ANH));
    world.server.lose_replies("1000001", true);
    // The server's own copy is held back as well, by cutting the connection first.
    world.server.drop_sockets("1000001");
    world
        .answer(
            world
                .engine()
                .send_text(&account, &with(ANH), "x".into(), None, vec![]),
        )
        .unwrap();
    wait("a result", || {
        state(&world, account, 0) != MessageState::Sending
    });
    wait("the echo", || {
        state(&world, account, 0) == MessageState::Sent
    });
    assert_eq!(world.server.sent_by("1000001").len(), 1, "sent once");
    assert_eq!(world.engine().message_window(&account, &with(ANH)).len(), 1);
}

#[test]
fn stopping_while_sending_leaves_the_result_open() {
    let mut world = World::new();
    let account = world.sign_in("1000001");
    world
        .server
        .delay_replies("1000001", Duration::from_secs(30));
    world.server.drop_sockets("1000001");
    world
        .answer(
            world
                .engine()
                .send_text(&account, &with(ANH), "x".into(), None, vec![]),
        )
        .unwrap();
    world.answer(world.engine().sign_out(&account)).unwrap();
    assert_eq!(
        world.open(account, &with(ANH))[0].state,
        MessageState::Uncertain
    );
    world.restart();
    wait("the list", || {
        !world.engine().conversations(&account).is_empty()
    });
    assert_eq!(
        world.open(account, &with(ANH))[0].state,
        MessageState::Uncertain
    );
}

#[test]
fn blank_messages_are_refused() {
    let world = World::new();
    let account = world.sign_in("1000001");
    let request = world
        .engine()
        .send_text(&account, &with(ANH), " \n ".into(), None, vec![]);
    assert_eq!(world.answer(request), Err(ErrorCode::Rejected));
    assert!(world.engine().conversations(&account).is_empty());
}

#[test]
fn reading_clears_the_unread_count() {
    let world = World::new();
    let account = world.sign_in("1000001");
    (0..3).for_each(|n| drop(world.server.push("1000001", ANH, &n.to_string())));
    wait("three unread", || world.info(account).unread == 3);
    world
        .answer(world.engine().mark_read(&account, &with(ANH), true))
        .unwrap();
    assert_eq!(world.info(account).unread, 0);
    assert_eq!(world.engine().conversations(&account)[0].unread, 0);
}

#[test]
fn new_messages_join_the_open_window_and_paging_works() {
    let world = World::new();
    let account = world.sign_in("1000001");
    (0..300).for_each(|n| drop(world.server.push("1000001", ANH, &format!("{n}"))));
    wait("all messages", || world.info(account).unread == 300);
    let engine = world.engine();
    let ends = || {
        let window = engine.message_window(&account, &with(ANH));
        (
            window.first().unwrap().body.clone(),
            window.last().unwrap().body.clone(),
            window.len(),
        )
    };
    world.open(account, &with(ANH));
    assert_eq!(ends(), ("250".into(), "299".into(), 50));
    world.server.push("1000001", ANH, "300");
    wait("the new one", || ends() == ("250".into(), "300".into(), 51));

    (0..4).for_each(|_| {
        world
            .answer(engine.load_older(&account, &with(ANH)))
            .unwrap()
    });
    assert_eq!(ends(), ("50".into(), "249".into(), 200));
    // The reader is further up: a new message must not move what they see.
    world.server.push("1000001", ANH, "301");
    wait("the new one", || {
        engine.conversations(&account)[0].preview == "301"
    });
    assert_eq!(ends(), ("50".into(), "249".into(), 200));
    (0..2).for_each(|_| {
        world
            .answer(engine.load_newer(&account, &with(ANH)))
            .unwrap()
    });
    assert_eq!(ends(), ("102".into(), "301".into(), 200));
    world.server.push("1000001", ANH, "302");
    wait("the new one", || {
        ends() == ("103".into(), "302".into(), 200)
    });
}

#[test]
fn styles_are_sent_kept_and_come_back() {
    let mut world = World::new();
    let account = world.sign_in("1000001");
    world.open(account, &with(ANH));
    let styles = vec![
        Style {
            start: 0,
            length: 3,
            look: "b,i".into(),
        },
        Style {
            start: 0,
            length: 6,
            look: "c_15a85f".into(),
        },
    ];
    let text = "Chào Ánh".to_owned();
    let engine = world.engine();
    let request = engine.send_styled(&account, &with(ANH), text, None, vec![], styles.clone());
    world.answer(request).unwrap();
    let row = || world.engine().message_window(&account, &with(ANH))[0].clone();
    wait("the message", || row().state == MessageState::Sent);
    assert_eq!(row().styles, styles);
    world.restart();
    assert_eq!(world.open(account, &with(ANH))[0].styles, styles);
}
