mod common;

use common::{ANH, World, wait, with};
use im_engine::{Change, Reminder, Repeat};
use im_model::{AccountId, ConversationId, ConversationKind, ErrorCode};

const ME: &str = "1000001";

fn list(world: &World, account: AccountId, of: &ConversationId) -> Vec<Reminder> {
    let request = world.engine().load_reminders(&account, of);
    world.answer(request).unwrap();
    world.engine().take_reminders(request).unwrap()
}

#[test]
fn reminders_are_made_listed_and_removed() {
    let world = World::new();
    let account = world.sign_in(ME);
    let place = with(ANH);
    assert!(
        list(&world, account, &place).is_empty(),
        "the server says so with an error"
    );
    for (title, start, repeat) in [
        ("sau", 9_000, Repeat::Weekly),
        ("trước", 5_000, Repeat::Never),
    ] {
        let request = world
            .engine()
            .create_reminder(&account, &place, title, start, repeat);
        world.answer(request).unwrap();
        // The answer already brings the new list.
        assert!(
            world
                .engine()
                .take_reminders(request)
                .unwrap()
                .iter()
                .any(|r| r.title == title)
        );
    }
    let known = list(&world, account, &place);
    let short: Vec<_> = known
        .iter()
        .map(|r| (&*r.title, r.start_ms, r.repeat, r.ours))
        .collect();
    assert_eq!(
        short,
        [
            ("trước", 5_000, Repeat::Never, true),
            ("sau", 9_000, Repeat::Weekly, true)
        ]
    );

    let request = world
        .engine()
        .remove_reminder(&account, &place, &known[0].id);
    world.answer(request).unwrap();
    assert_eq!(world.engine().take_reminders(request).unwrap().len(), 1);
    world.server.refuse_messages(ME, Some(1));
    let refused = world
        .engine()
        .remove_reminder(&account, &place, &known[1].id);
    assert_eq!(world.answer(refused), Err(ErrorCode::Rejected));
}

#[test]
fn a_reminder_is_changed() {
    let world = World::new();
    let account = world.sign_in(ME);
    world.server.add_group(ME, "9000001", "Lớp", &[]);
    let group = ConversationId {
        kind: ConversationKind::Group,
        remote_id: "9000001".into(),
    };
    for place in [with(ANH), group] {
        let made = world
            .engine()
            .create_reminder(&account, &place, "Họp", 5_000, Repeat::Never);
        world.answer(made).unwrap();
        let old = &list(&world, account, &place)[0];
        let changed = world.engine().change_reminder(
            &account,
            &place,
            &old.id,
            "Họp lớn",
            9_000,
            Repeat::Weekly,
        );
        world.answer(changed).unwrap();
        let known = world.engine().take_reminders(changed).unwrap();
        assert_eq!(known.len(), 1, "it is still the same one");
        let new = &known[0];
        assert_eq!(
            (&*new.id, &*new.title, new.start_ms, new.repeat, new.ours),
            (&*old.id, "Họp lớn", 9_000, Repeat::Weekly, true)
        );
        let gone = world
            .engine()
            .change_reminder(&account, &place, "1", "x", 9_000, Repeat::Never);
        assert_eq!(world.answer(gone), Err(ErrorCode::NotFound));
    }
}

#[test]
fn a_group_learns_whether_we_come() {
    let world = World::new();
    let account = world.sign_in(ME);
    world.server.add_group(ME, "9000001", "Lớp", &[]);
    let group = ConversationId {
        kind: ConversationKind::Group,
        remote_id: "9000001".into(),
    };
    let made = world
        .engine()
        .create_reminder(&account, &group, "Họp", 5_000, Repeat::Never);
    world.answer(made).unwrap();
    let old = &list(&world, account, &group)[0];
    assert_eq!((old.yes, old.no, old.answer), (0, 0, None));
    for (comes, expected) in [(true, (1, 0, Some(true))), (false, (0, 1, Some(false)))] {
        let answered = world
            .engine()
            .answer_reminder(&account, &group, &old.id, comes);
        world.answer(answered).unwrap();
        let known = world.engine().take_reminders(answered).unwrap();
        assert_eq!((known[0].yes, known[0].no, known[0].answer), expected);
        let asked = world.engine().load_reminder_answers(&account, &old.id);
        world.answer(asked).unwrap();
        let ours = |said: bool| if said { vec![ME.to_owned()] } else { vec![] };
        assert_eq!(
            world.engine().take_reminder_answers(asked).unwrap(),
            (ours(comes), ours(!comes))
        );
    }
    // Between two people nobody asks.
    let refused = world
        .engine()
        .answer_reminder(&account, &with(ANH), "1", true);
    assert_eq!(world.answer(refused), Err(ErrorCode::Rejected));
}

#[test]
fn a_reminder_made_elsewhere_is_announced() {
    let world = World::new();
    let account = world.sign_in(ME);
    world.engine().take_changes();
    world.server.remind_elsewhere(ME, ANH, "Họp", 5_000);
    wait("the news", || {
        world
            .engine()
            .take_changes()
            .contains(&Change::Reminders(account))
    });
    assert_eq!(list(&world, account, &with(ANH))[0].title, "Họp");
}
