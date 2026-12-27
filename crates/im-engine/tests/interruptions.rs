//! What happens when something ends, breaks or is locked at a bad moment.

mod common;

use std::time::Duration;

use common::{ANH, World, bodies, wait, with};
use im_engine::{AccountStatus, LoginState};
use im_model::{ErrorCode, MessageState};

#[test]
fn a_missed_message_is_news_even_if_the_overview_brings_it_first() {
    let mut world = World::new();
    let account = world.sign_in("1000001");
    world.server.push("1000001", ANH, "cũ");
    wait("the first", || world.info(account).unread == 1);
    world
        .answer(world.engine().mark_read(&account, &with(ANH), true))
        .unwrap();
    world.stop();

    world.server.preload("1000001", true);
    world.server.refuse_sockets("1000001", true);
    world.server.push("1000001", ANH, "lỡ");
    world.start();
    let preview = || world.engine().conversations(&account)[0].preview.clone();
    wait("the overview", || {
        !world.engine().conversations(&account).is_empty() && preview() == "lỡ"
    });
    world.server.refuse_sockets("1000001", false);
    wait("the message to count", || world.info(account).unread == 1);

    // Once seen, nothing brings it back.
    world
        .answer(world.engine().mark_read(&account, &with(ANH), true))
        .unwrap();
    let reads = world.server.queue_reads("1000001");
    world.restart();
    wait("the queue", || world.server.queue_reads("1000001") > reads);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(world.info(account).unread, 0);
}

#[test]
fn nothing_stays_on_its_way_once_the_session_has_ended() {
    let world = World::new();
    let account = world.sign_in("1000001");
    world.open(account, &with(ANH));
    world
        .server
        .delay_replies("1000001", Duration::from_secs(60));
    world.server.swallow_messages("1000001", true);
    for text in ["một", "hai", "ba"] {
        let request = world
            .engine()
            .send_text(&account, &with(ANH), text.into(), None, vec![]);
        world.answer(request).unwrap();
    }
    wait("the first request", || {
        !world.server.sent_by("1000001").is_empty()
    });
    world.server.expire("1000001");
    world.wait_status(account, AccountStatus::Expired);
    let states = || -> Vec<_> {
        let rows = world.engine().message_window(&account, &with(ANH));
        rows.iter().map(|row| row.state).collect()
    };
    // The first may have arrived, the others certainly did not.
    wait("the shown messages to say so", || {
        states()
            == [
                MessageState::Uncertain,
                MessageState::Failed,
                MessageState::Failed,
            ]
    });
}

#[test]
fn a_message_typed_while_the_application_still_connects_is_shown_at_once() {
    let mut world = World::new();
    let account = world.sign_in("1000001");
    world.stop();
    world.server.expire("1000001");
    world.server.hold_info("1000001", Duration::from_secs(2));
    world.start();
    wait("the account to open", || {
        !matches!(
            world.answer(world.engine().open_conversation(&account, &with(ANH))),
            Err(ErrorCode::Internal)
        )
    });
    let mut request =
        world
            .engine()
            .send_text(&account, &with(ANH), "quan trọng".into(), None, vec![]);
    // The session starts a moment after its database is open.
    while world.answer(request) == Err(ErrorCode::SessionExpired) {
        request = world
            .engine()
            .send_text(&account, &with(ANH), "quan trọng".into(), None, vec![]);
    }
    assert_eq!(world.info(account).status, AccountStatus::Connecting);
    let rows = || world.engine().message_window(&account, &with(ANH));
    wait("the message", || bodies(&rows()) == ["quan trọng"]);
    assert_eq!(rows()[0].state, MessageState::Sending);

    world.wait_status(account, AccountStatus::Expired);
    wait("its fate", || rows()[0].state == MessageState::Failed);
}

#[test]
fn history_is_not_news_even_if_its_first_reading_breaks_off() {
    let mut world = World::new();
    for n in 0..100 {
        world.server.push("1000001", ANH, &n.to_string());
    }
    world.server.cut_after_first_page("1000001");
    let account = world.sign_in("1000001");
    let preview = |text: &str| {
        let list = world.engine().conversations(&account);
        list.first().is_some_and(|c| c.preview == text)
    };
    wait("everything", || preview("99"));
    assert_eq!(world.info(account).unread, 0);

    world.server.push("1000001", ANH, "mới");
    wait("news", || world.info(account).unread == 1);
    world.stop();
    world.server.push("1000001", ANH, "lỡ");
    world.start();
    wait("missed news", || world.info(account).unread == 2);
}

#[test]
fn an_account_that_cannot_be_deleted_stays_and_stays_signed_out() {
    let mut world = World::new();
    let account = world.sign_in("1000001");
    world.secrets.lock(true);
    let refused = world.answer(world.engine().delete_data(&account));
    assert_eq!(refused, Err(ErrorCode::Unavailable));
    assert_eq!(world.info(account).status, AccountStatus::Expired);

    world.secrets.lock(false);
    world.restart();
    world.wait_status(account, AccountStatus::Expired);
    world.answer(world.engine().delete_data(&account)).unwrap();
    assert!(world.engine().account_infos().is_empty());
    assert!(!world.folder_of(account).exists());
}

#[test]
fn an_account_behind_a_locked_key_store_opens_later() {
    let mut world = World::new();
    let account = world.sign_in("1000001");
    world.stop();
    world.secrets.lock(true);
    world.start();
    world.wait_status(account, AccountStatus::Unavailable);

    let session = world.folder_of(account).join("session.bin");
    let refused = world.answer(world.engine().sign_out(&account));
    assert_eq!(refused, Err(ErrorCode::Unavailable));
    assert!(session.exists(), "it may still be good");
    let still = world.answer(world.engine().reopen(&account));
    assert_eq!(still, Err(ErrorCode::Unavailable));

    world.secrets.lock(false);
    world.answer(world.engine().reopen(&account)).unwrap();
    world.wait_status(account, AccountStatus::Online);
}

#[test]
fn a_finished_login_tells_whose_it_was() {
    let world = World::new();
    let first = world.sign_in("1000001");
    world.server.scan_as("2000001");
    let login = world.engine().start_login(None);
    assert_eq!(world.engine().login_account(login), None);
    wait("the login", || {
        world.engine().login_state(login) == Some(LoginState::Authorized)
    });
    let second = world.engine().login_account(login).unwrap();
    assert_ne!(first, second);
    assert_eq!(world.info(second).display_name, "Bình");
}
