//! Texts that are sent at a certain time.

mod common;

use std::time::{SystemTime, UNIX_EPOCH};

use common::{ANH, World, bodies, wait, with};
use im_engine::{AccountStatus, Later};
use im_model::{AccountId, ErrorCode, Mention, Style};

const ME: &str = "1000001";
const MINUTE: i64 = 60_000;

fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    i64::try_from(since.as_millis()).unwrap()
}

fn later(world: &World, account: AccountId) -> Vec<Later> {
    let request = world.engine().load_later(&account, &with(ANH));
    world.answer(request).unwrap();
    world.engine().take_later(request).unwrap()
}

fn plan(world: &World, account: AccountId, text: &str, due_ms: i64) {
    let mention = Mention {
        user_id: ANH.into(),
        start: 0,
        length: 4,
    };
    let style = Style {
        start: 5,
        length: 2,
        look: "b,c_db342e".into(),
    };
    let planned = world.engine().send_later(
        &account,
        &with(ANH),
        text.into(),
        vec![mention],
        vec![style],
        due_ms,
    );
    world.answer(planned).unwrap();
}

#[test]
fn a_text_is_sent_when_its_time_has_come() {
    let world = World::new();
    let account = world.sign_in(ME);
    world.open(account, &with(ANH));
    plan(&world, account, "@Ánh thứ hai", now() + 60 * MINUTE);
    plan(&world, account, "@Ánh thứ nhất", now() + 700);
    let waiting = later(&world, account);
    let texts: Vec<_> = waiting.iter().map(|one| &*one.content.body).collect();
    assert_eq!(texts, ["@Ánh thứ nhất", "@Ánh thứ hai"]);
    let rows = || world.engine().message_window(&account, &with(ANH));
    assert!(rows().is_empty(), "not yet");
    wait("the first one", || !rows().is_empty());
    assert_eq!(bodies(&rows()), ["@Ánh thứ nhất"]);
    assert_eq!(rows()[0].mentions[0].user_id, ANH);
    assert_eq!(rows()[0].styles[0].look, "b,c_db342e");

    let second = later(&world, account);
    assert_eq!(second.len(), 1);
    let now = world.engine().send_later_now(&account, second[0].id);
    world.answer(now).unwrap();
    wait("the second one", || rows().len() == 2);
    assert!(later(&world, account).is_empty());
    let again = world.engine().send_later_now(&account, second[0].id);
    assert_eq!(world.answer(again), Err(ErrorCode::NotFound));
    let empty = world
        .engine()
        .send_later(&account, &with(ANH), " ".into(), vec![], vec![], 1);
    assert_eq!(world.answer(empty), Err(ErrorCode::Rejected));
}

#[test]
fn what_was_missed_waits_for_a_decision() {
    let mut world = World::new();
    let account = world.sign_in(ME);
    plan(&world, account, "@Ánh ngủ ngon", now() - 6 * MINUTE);
    wait("it to be missed", || {
        later(&world, account).first().is_some_and(|one| one.missed)
    });
    // A little late is still in time, once there is a connection again.
    world.server.refuse_sockets(ME, true);
    world.server.drop_sockets(ME);
    world.wait_status(account, AccountStatus::Offline);
    plan(&world, account, "@Ánh tới chưa", now() - 1000);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(later(&world, account).len(), 2);
    world.server.refuse_sockets(ME, false);
    wait("the one that is not too late", || {
        later(&world, account).len() == 1
    });
    world.restart();
    world.wait_status(account, AccountStatus::Online);
    let missed = later(&world, account);
    assert_eq!((missed.len(), missed[0].missed), (1, true));
    let removed = world.engine().remove_later(&account, missed[0].id);
    world.answer(removed).unwrap();
    assert!(later(&world, account).is_empty());
    let rows = world.open(account, &with(ANH));
    assert_eq!(bodies(&rows), ["@Ánh tới chưa"]);
}
