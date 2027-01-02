//! Conversations that are hidden, and messages that go away by themselves.

mod common;

use common::{ANH, World, wait, with};
use im_engine::AccountStatus;
use im_model::{AccountId, ConversationSummary, ErrorCode};
use serde_json::json;

const ME: &str = "1000001";
const OTHER: &str = "1000003";
const DAY_MS: i64 = 24 * 3600 * 1000;

fn written_to(world: &World) -> AccountId {
    let account = world.sign_in(ME);
    world.server.push(ME, ANH, "kín");
    world.server.push(ME, OTHER, "hở");
    wait("both", || world.info(account).unread == 2);
    account
}

fn of_anh(world: &World, account: AccountId) -> ConversationSummary {
    let list = world.engine().conversations(&account);
    list.iter().find(|c| c.id == with(ANH)).unwrap().clone()
}

#[test]
fn nothing_is_hidden_before_there_are_digits_to_find_it_again() {
    let world = World::new();
    let account = written_to(&world);
    let hide = || world.answer(world.engine().set_hidden(&account, &with(ANH), true));
    assert_eq!(hide(), Err(ErrorCode::NotFound));
    assert!(!world.engine().has_hidden_pin(&account));
    let choose =
        |old: &str, new: &str| world.answer(world.engine().set_hidden_pin(&account, old, new));
    assert_eq!(choose("", "12a4"), Err(ErrorCode::Rejected));
    choose("", "1234").unwrap();
    assert!(world.engine().has_hidden_pin(&account));
    hide().unwrap();
    assert!(of_anh(&world, account).hidden);
}

#[test]
fn what_is_hidden_does_not_count_and_opens_with_the_digits() {
    let mut world = World::new();
    let account = written_to(&world);
    let choose = world.engine().set_hidden_pin(&account, "", "1234");
    world.answer(choose).unwrap();
    let hide = world.engine().set_hidden(&account, &with(ANH), true);
    world.answer(hide).unwrap();
    assert_eq!(world.info(account).unread, 1);
    assert_eq!(of_anh(&world, account).unread, 1);

    world.restart();
    world.wait_status(account, AccountStatus::Online);
    assert!(of_anh(&world, account).hidden);
    let opens = |digits: &str| world.engine().opens_hidden(&account, digits);
    assert!(opens("1234"));
    assert!(!opens("1235") && !opens("") && !opens("12345"));

    let change = |old: &str| world.answer(world.engine().set_hidden_pin(&account, old, "5678"));
    assert_eq!(change("1235"), Err(ErrorCode::Rejected));
    change("1234").unwrap();
    assert!(world.engine().opens_hidden(&account, "5678"));
    let show = world.engine().set_hidden(&account, &with(ANH), false);
    world.answer(show).unwrap();
    assert_eq!(world.info(account).unread, 2);
}

#[test]
fn without_digits_nothing_opens() {
    let world = World::new();
    let account = world.sign_in(ME);
    assert!(!world.engine().opens_hidden(&account, ""));
    assert!(!world.engine().opens_hidden(&account, "0000"));
}

#[test]
fn a_message_goes_away_when_its_time_is_over() {
    let world = World::new();
    let account = written_to(&world);
    world.engine().open_conversation(&account, &with(ANH));
    world.server.push_passing(ME, ANH, "thoáng qua", 1500);
    wait("the message", || {
        of_anh(&world, account).preview == "thoáng qua"
    });
    wait("its end", || of_anh(&world, account).preview == "kín");
}

#[test]
fn our_messages_live_as_long_as_the_conversation_says() {
    let world = World::new();
    let account = written_to(&world);
    let say = |text: &str| {
        world
            .engine()
            .send_text(&account, &with(ANH), text.into(), None, vec![])
    };
    let live = |ms| world.answer(world.engine().set_lifetime(&account, &with(ANH), ms));
    live(DAY_MS).unwrap();
    assert_eq!(of_anh(&world, account).lifetime_ms, DAY_MS);
    assert_eq!(live(-1), Err(ErrorCode::Rejected));
    let sent = say("một ngày");
    world.answer(sent).unwrap();
    wait("the server to have it", || {
        world.server.sent_lifetimes(ME) == [DAY_MS]
    });
    live(0).unwrap();
    let sent = say("mãi mãi");
    world.answer(sent).unwrap();
    wait("the second one", || {
        world.server.sent_lifetimes(ME) == [DAY_MS, 0]
    });
}

#[test]
fn a_message_shows_that_its_conversation_has_another_lifetime_now() {
    let world = World::new();
    let account = written_to(&world);
    let elsewhere = |ms: i64| {
        let path = "/api/conv/autodelete/updateConvers";
        let body = json!({"threadId": ANH, "isGroup": 0, "ttl": ms});
        // We do not understand the news of it.
        world.server.arrange_elsewhere(ME, path, &body, "unknown");
    };
    elsewhere(DAY_MS);
    world.server.push_passing(ME, ANH, "một ngày", 86_400_000);
    wait("the lifetime", || {
        of_anh(&world, account).lifetime_ms == DAY_MS
    });
    elsewhere(0);
    world.server.push(ME, ANH, "mãi mãi");
    wait("its end", || of_anh(&world, account).lifetime_ms == 0);
}

#[test]
fn what_was_hidden_elsewhere_while_we_were_offline_is_hidden_here() {
    let world = World::new();
    let account = written_to(&world);
    assert!(!of_anh(&world, account).hidden);
    world.server.refuse_sockets(ME, true);
    world.server.drop_sockets(ME);
    world.wait_status(account, AccountStatus::Offline);
    let threads = json!([{"thread_id": ANH, "is_group": 0}]).to_string();
    let body = json!({"add_threads": threads, "del_threads": "[]"});
    // The news of it reaches nobody.
    let path = "/api/hiddenconvers/add-remove";
    world.server.arrange_elsewhere(ME, path, &body, "hidden");
    world.server.refuse_sockets(ME, false);
    world.wait_status(account, AccountStatus::Online);
    wait("it to be hidden", || of_anh(&world, account).hidden);
}

#[test]
fn a_start_without_a_network_is_made_up_for() {
    let mut world = World::new();
    let account = written_to(&world);
    world.stop();
    let threads = json!([{"thread_id": ANH, "is_group": 0}]).to_string();
    let body = json!({"add_threads": threads, "del_threads": "[]"});
    let path = "/api/hiddenconvers/add-remove";
    world.server.arrange_elsewhere(ME, path, &body, "hidden");
    world.server.go_away(true);
    world.start();
    world.wait_status(account, AccountStatus::Offline);
    world.server.go_away(false);
    world.wait_status(account, AccountStatus::Online);
    wait("it to be hidden", || of_anh(&world, account).hidden);
}
