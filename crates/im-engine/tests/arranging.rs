//! Pinned, silenced and labelled conversations.

mod common;

use std::time::{Duration, Instant};

use common::{ANH, World, wait, with};
use im_engine::{AccountStatus, LabelChange};
use im_model::{AccountId, ErrorCode, Label};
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
        Ok(world.engine().take_account_settings(request).unwrap().0)
    };
    let change = |name, value| settle(world.engine().change_setting(&account, name, value));
    let settings = settle(world.engine().load_account_settings(&account)).unwrap();
    assert_eq!(settings.len(), 10);
    // The service writes this one in another way than the others.
    assert_eq!(
        (
            settings["display_seen_status"],
            settings["show_online_status"]
        ),
        (1, 0)
    );
    for (name, value) in [
        ("display_seen_status", 0),
        ("show_online_status", 1),
        ("view_birthday", 2),
    ] {
        assert_eq!(change(name, value).unwrap()[name], value);
    }
    let settings = settle(world.engine().load_account_settings(&account)).unwrap();
    assert_eq!(
        (settings["view_birthday"], settings["receive_message"]),
        (2, 1)
    );
    let sent = world.server.requests().len();
    for (name, value) in [("view_birthday", 7), ("setting_2FA_status", 0), ("", 1)] {
        assert_eq!(change(name, value), Err(ErrorCode::Rejected));
    }
    assert_eq!(
        world.server.requests().len(),
        sent,
        "nothing else is even asked for"
    );
    world.server.refuse_messages(ME, Some(1));
    assert_eq!(change("view_birthday", 0), Err(ErrorCode::Rejected));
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

#[test]
fn labels_are_made_renamed_and_removed() {
    let world = World::new();
    let account = written_to(&world);
    wait("the labels", || !world.engine().labels(&account).is_empty());
    let change = |change| world.answer(world.engine().change_label(&account, change));
    let label = |name: &str, color: &str| LabelChange::Create {
        name: name.into(),
        color: color.into(),
    };
    change(label("Gia đình", "#00ff00")).unwrap();
    let labels = world.engine().labels(&account);
    let made = labels
        .iter()
        .find(|l| l.name == "Gia đình")
        .unwrap()
        .clone();
    assert_eq!((made.id, labels.len()), (5, 2));
    let give = world
        .engine()
        .set_label(&account, &with(ANH), Some(made.id));
    world.answer(give).unwrap();
    let renamed = Label {
        name: "Nhà".into(),
        ..made.clone()
    };
    change(LabelChange::Edit(renamed.clone())).unwrap();
    assert!(world.engine().labels(&account).contains(&renamed));
    let of_anh = || {
        let list = world.engine().conversations(&account);
        list.iter().find(|c| c.id == with(ANH)).unwrap().label
    };
    assert_eq!(of_anh(), Some(made.id));
    change(LabelChange::Remove(made.id)).unwrap();
    assert_eq!((of_anh(), world.engine().labels(&account).len()), (None, 1));

    assert_eq!(change(LabelChange::Edit(made)), Err(ErrorCode::NotFound));
    for (name, color) in [
        ("  ", "#00ff00"),
        ("a", "red"),
        (&*"a".repeat(41), "#00ff00"),
    ] {
        assert_eq!(
            change(label(name, color)),
            Err(ErrorCode::Rejected),
            "{name} {color}"
        );
    }
}

#[test]
fn a_mark_is_known_to_the_server_until_the_conversation_is_opened() {
    let mut world = World::new();
    let account = written_to(&world);
    let read = world.engine().mark_read(&account, &with(ANH), false);
    world.answer(read).unwrap();
    let marked = |world: &World| {
        let list = world.engine().conversations(&account);
        list.iter().any(|c| c.id == with(ANH) && c.marked)
    };
    let mark = world.engine().set_marked(&account, &with(ANH), true);
    world.answer(mark).unwrap();
    assert!(marked(&world));
    world.restart();
    world.wait_status(account, AccountStatus::Online);
    wait("the overview", || world.info(account).complete);
    assert!(marked(&world));
    let read = world.engine().mark_read(&account, &with(ANH), false);
    world.answer(read).unwrap();
    assert!(!marked(&world));
    world.restart();
    world.wait_status(account, AccountStatus::Online);
    wait("the overview", || world.info(account).complete);
    assert!(!marked(&world), "the server has forgotten it as well");
}

#[test]
fn an_older_answer_does_not_undo_a_change() {
    let mut world = World::new();
    let account = written_to(&world);
    let mark = world.engine().set_marked(&account, &with(ANH), true);
    world.answer(mark).unwrap();
    let asked = |world: &World| {
        let asked = world.server.requests();
        let marks = asked.iter().filter(|r| r.path.ends_with("getUnreadMark"));
        marks.count()
    };
    let before = asked(&world);
    // The answer about all marks is on its way for a while, and says what was true when it was asked for.
    world.server.delay_replies(ME, Duration::from_millis(400));
    world.restart();
    wait("the question", || asked(&world) > before);
    world.server.delay_replies(ME, Duration::ZERO);
    let unmark = world.engine().set_marked(&account, &with(ANH), false);
    world.answer(unmark).unwrap();
    std::thread::sleep(Duration::from_millis(900));
    let list = world.engine().conversations(&account);
    assert!(!list.iter().any(|c| c.marked));
}

#[test]
fn a_cleared_conversation_is_gone_from_here_only() {
    let world = World::new();
    let account = written_to(&world);
    world.open(account, &with(ANH));
    let clear = world.engine().clear_conversation(&account, &with(ANH));
    world.answer(clear).unwrap();
    assert!(
        world
            .engine()
            .message_window(&account, &with(ANH))
            .is_empty()
    );
    assert_eq!(order(&world, account), [OTHER]);
    let asked = world.server.requests();
    assert!(!asked.iter().any(|r| r.path.contains("/delete")));
    world.server.push(ME, ANH, "ba");
    wait("the new one", || order(&world, account).len() == 2);
    // The window follows the list.
    let window = || world.engine().message_window(&account, &with(ANH)).len();
    wait("it in the window", || window() > 0);
    assert_eq!(window(), 1);
}

#[test]
fn there_can_be_a_box_for_those_that_matter_less() {
    let mut world = World::new();
    let account = written_to(&world);
    let aside = |world: &World| {
        let list = world.engine().conversations(&account);
        let aside = list.iter().filter(|c| c.aside);
        aside.map(|c| c.id.clone()).collect::<Vec<_>>()
    };
    assert!(!world.engine().has_two_boxes(&account));
    let two = world.engine().set_two_boxes(&account, true);
    world.answer(two).unwrap();
    assert!(world.engine().has_two_boxes(&account));
    assert!(aside(&world).is_empty());
    let put = world.engine().set_aside(&account, &with(ANH), true);
    world.answer(put).unwrap();
    assert_eq!(aside(&world), [with(ANH)]);

    // Before the server can have said anything about it.
    let silence = Duration::from_secs(5);
    world.server.delay_replies(ME, silence);
    let start = Instant::now();
    world.restart();
    wait("what is kept here", || aside(&world) == [with(ANH)]);
    assert!(world.engine().has_two_boxes(&account));
    assert!(start.elapsed() < silence);
    world.server.delay_replies(ME, Duration::ZERO);
    world.wait_status(account, AccountStatus::Online);
    wait("the overview", || world.info(account).complete);
    assert_eq!(aside(&world), [with(ANH)]);

    let one = world.engine().set_two_boxes(&account, false);
    world.answer(one).unwrap();
    assert!(aside(&world).is_empty(), "there is only one box");
    let two = world.engine().set_two_boxes(&account, true);
    world.answer(two).unwrap();
    assert_eq!(aside(&world), [with(ANH)], "the server has kept it");
    let back = world.engine().set_aside(&account, &with(ANH), false);
    world.answer(back).unwrap();
    assert!(aside(&world).is_empty());
}
