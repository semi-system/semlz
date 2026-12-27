mod common;

use common::{ANH, World, wait, with};
use im_engine::{Change, Reminder, Repeat};
use im_model::{AccountId, ConversationId, ErrorCode};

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
