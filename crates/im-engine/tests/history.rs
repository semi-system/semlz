//! What was written before, from the phone.

mod common;

use common::{ANH, World, wait, with};
use im_engine::TransferStep;
use im_model::{AccountId, ConversationId, ConversationKind, ErrorCode};
use im_testserver::PhoneSays;

const ME: &str = "1000001";
const GROUP: &str = "9000001";

fn start(says: PhoneSays) -> (World, AccountId) {
    let world = World::new();
    world
        .server
        .add_group(ME, GROUP, "Lớp cũ", &[("1000007", "Hoa")]);
    let old = 1_700_000_000_000;
    let written = [
        (ANH, ANH, old, "một"),
        (ANH, ME, old + 1, "hai"),
        (GROUP, "1000007", old + 2, "ba"),
        ("1000008", "1000008", old + 3, "ai đó"),
    ];
    world.server.set_phone(ME, says, &written);
    world
        .server
        .add_stranger(ME, "1000008", "Người Lạ", "0900000008");
    let account = world.sign_in(ME);
    wait("the names", || {
        !world.engine().contacts(&account).is_empty()
    });
    (world, account)
}

fn bodies(world: &World, account: AccountId, id: &ConversationId) -> Vec<(String, String, bool)> {
    let rows = world.open(account, id);
    rows.iter()
        .map(|row| (row.body.clone(), row.sender_name.clone(), row.outgoing))
        .collect()
}

#[test]
fn what_the_phone_has_comes_in_without_being_news() {
    let (world, account) = start(PhoneSays::Yes);
    world.server.push(ME, ANH, "mới");
    wait("the new one", || world.info(account).unread == 1);
    let bring = || {
        let request = world.engine().bring_history(&account, 0);
        world.answer(request).unwrap();
        world.engine().take_size(request)
    };
    assert_eq!(bring(), Some(4));
    let direct = bodies(&world, account, &with(ANH));
    let texts: Vec<_> = direct
        .iter()
        .map(|(body, _, out)| (&**body, *out))
        .collect();
    assert_eq!(texts, [("một", false), ("hai", true), ("mới", false)]);
    let group = ConversationId {
        kind: ConversationKind::Group,
        remote_id: GROUP.into(),
    };
    assert_eq!(
        bodies(&world, account, &group),
        [("ba".into(), "Hoa".into(), false)]
    );
    let stranger = bodies(&world, account, &with("1000008"));
    assert_eq!(stranger, [("ai đó".into(), "Người Lạ".into(), false)]);
    assert_eq!(world.info(account).unread, 1, "old messages are no news");
    assert_eq!(world.engine().history_step(&account), None);

    // Once more: nothing comes twice.
    assert_eq!(bring(), Some(4));
    assert_eq!(bodies(&world, account, &with(ANH)).len(), 3);
}

#[test]
fn a_phone_that_does_not_want_to_is_understood() {
    for (says, expected) in [
        (PhoneSays::No, ErrorCode::Rejected),
        (PhoneSays::Busy, ErrorCode::Unavailable),
        (PhoneSays::Damaged, ErrorCode::Internal),
    ] {
        let (world, account) = start(says);
        let answer = world.answer(world.engine().bring_history(&account, 0));
        assert_eq!(answer, Err(expected), "{says:?}");
        assert!(world.engine().conversations(&account).is_empty());
    }
}

#[test]
fn a_silent_phone_can_be_given_up() {
    let (world, account) = start(PhoneSays::Asking);
    let request = world.engine().bring_history(&account, 0);
    wait("the question on the phone", || {
        world.engine().history_step(&account) == Some(TransferStep::Asking)
    });
    let second = world.engine().bring_history(&account, 0);
    assert_eq!(
        world.answer(second),
        Err(ErrorCode::Rejected),
        "one at a time"
    );
    world.engine().cancel_history(&account);
    assert_eq!(world.answer(request), Ok(()));
    assert_eq!(world.engine().history_step(&account), None);
}
