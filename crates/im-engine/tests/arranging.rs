//! Pinned, silenced and labelled conversations.

mod common;

use common::{ANH, World, wait, with};
use im_engine::AccountStatus;
use im_model::{AccountId, ErrorCode};
use serde_json::json;

const ME: &str = "1000001";
const OTHER: &str = "1000003";

/// Two people have written, first Ánh and then the other.
fn written_to(world: &World) -> AccountId {
    world.server.set_labels(
        ME,
        &json!([{"id": 4, "text": "Công việc", "color": "#ff0000", "conversations": []}]),
    );
    let account = world.sign_in(ME);
    world.server.push(ME, ANH, "một");
    world.server.push(ME, OTHER, "hai");
    wait("both", || world.info(account).unread == 2);
    account
}

fn order(world: &World, account: AccountId) -> Vec<String> {
    let list = world.engine().conversations(&account);
    list.iter().map(|c| c.id.remote_id.clone()).collect()
}

#[test]
fn a_pinned_conversation_stays_on_top_and_after_a_restart() {
    let mut world = World::new();
    let account = written_to(&world);
    assert_eq!(order(&world, account), [OTHER, ANH]);
    world
        .answer(world.engine().set_pinned(&account, &with(ANH), true))
        .unwrap();
    assert_eq!(
        order(&world, account),
        [ANH, OTHER],
        "the moment it is answered"
    );
    assert!(world.engine().conversations(&account)[0].pinned);

    world.restart();
    world.wait_status(account, AccountStatus::Online);
    assert_eq!(order(&world, account), [ANH, OTHER]);
    world
        .answer(world.engine().set_pinned(&account, &with(ANH), false))
        .unwrap();
    assert_eq!(order(&world, account), [OTHER, ANH]);
}

#[test]
fn a_silenced_conversation_does_not_count() {
    let world = World::new();
    let account = written_to(&world);
    world
        .answer(world.engine().mute(&account, &with(ANH), -1))
        .unwrap();
    assert_eq!(world.info(account).unread, 1);
    let list = world.engine().conversations(&account);
    let silenced = list.iter().find(|c| c.id == with(ANH)).unwrap();
    assert_eq!((silenced.unread, silenced.muted_until_ms), (1, i64::MAX));
    world
        .answer(world.engine().mute(&account, &with(ANH), 0))
        .unwrap();
    assert_eq!(world.info(account).unread, 2);
}

#[test]
fn labels_are_known_and_given() {
    let world = World::new();
    let account = written_to(&world);
    wait("the labels", || !world.engine().labels(&account).is_empty());
    assert_eq!(world.engine().labels(&account)[0].name, "Công việc");
    let of = |id: &str| {
        let list = world.engine().conversations(&account);
        list.iter().find(|c| c.id.remote_id == id).unwrap().label
    };
    world
        .answer(world.engine().set_label(&account, &with(ANH), Some(4)))
        .unwrap();
    assert_eq!((of(ANH), of(OTHER)), (Some(4), None));
    let unknown = world.answer(world.engine().set_label(&account, &with(ANH), Some(5)));
    assert_eq!(unknown, Err(ErrorCode::NotFound));
    world
        .answer(world.engine().set_label(&account, &with(ANH), None))
        .unwrap();
    assert_eq!(of(ANH), None);
}

#[test]
fn settings_of_the_account_are_the_servers() {
    let world = World::new();
    let account = world.sign_in(ME);
    let settle = |request| {
        world.answer(request)?;
        Ok(world
            .engine()
            .take_account_settings(request)
            .unwrap()
            .shows_seen)
    };
    assert_eq!(
        settle(world.engine().load_account_settings(&account)),
        Ok(true)
    );
    assert_eq!(
        settle(world.engine().set_shows_seen(&account, false)),
        Ok(false)
    );
    assert_eq!(
        settle(world.engine().load_account_settings(&account)),
        Ok(false)
    );
    world.server.refuse_messages(ME, Some(1));
    assert_eq!(
        settle(world.engine().set_shows_seen(&account, true)),
        Err(ErrorCode::Rejected)
    );
}

#[test]
fn what_is_changed_on_the_phone_shows_here() {
    let world = World::new();
    let account = written_to(&world);
    let body = json!({"actionType": 1, "conversations": [format!("u{ANH}")]});
    let path = "/api/pinconvers/updatev2";
    world
        .server
        .arrange_elsewhere(ME, path, &body, "pinned_convers");
    wait("the pin", || order(&world, account) == [ANH, OTHER]);
    let body = json!({"toid": OTHER, "duration": -1, "action": 1, "startTime": 1, "muteType": 1});
    world
        .server
        .arrange_elsewhere(ME, "/api/social/profile/setmute", &body, "mute");
    wait("the silence", || world.info(account).unread == 1);
}
