//! Messages that everyone in a conversation keeps in sight.

mod common;

use common::{ANH, World, wait, with};
use im_engine::{Change, Pin};
use im_model::{AccountId, ConversationId, ConversationKind, ErrorCode};

const ME: &str = "1000001";
const GROUP: &str = "9000001";

fn list(world: &World, account: AccountId, of: &ConversationId) -> Vec<Pin> {
    let request = world.engine().load_pins(&account, of);
    world.answer(request).unwrap();
    world.engine().take_pins(request).unwrap()
}

/// Of the message that an answer or a pin names.
fn place(
    world: &World,
    account: AccountId,
    of: &ConversationId,
    ids: (&str, &str),
) -> Result<i64, ErrorCode> {
    let request = world.engine().find_original(&account, of, ids.0, ids.1);
    world.answer(request)?;
    Ok(world.engine().take_place(request).unwrap())
}

#[test]
fn a_message_is_pinned_found_and_released() {
    let world = World::new();
    let account = world.sign_in(ME);
    let of = with(ANH);
    world.open(account, &of);
    let id = world.server.push(ME, ANH, "Mã cửa là 1234");
    let rows = || world.engine().message_window(&account, &of);
    wait("the message", || !rows().is_empty());
    let message = rows()[0].clone();
    assert!(list(&world, account, &of).is_empty());

    let request = world
        .engine()
        .pin_message(&account, &of, message.local_id, "Mã cửa");
    world.answer(request).unwrap();
    // The answer already brings the new list.
    let pins = world.engine().take_pins(request).unwrap();
    assert_eq!(pins.len(), 1);
    let pinned = &pins[0].message;
    assert_eq!(
        (&*pinned.server_id, &*pinned.sender_id, &*pinned.text),
        (&*id, ANH, "Mã cửa")
    );
    assert_eq!(pins[0].creator, ME);

    let client = message.client_id.unwrap().to_string();
    for ids in [(&*id, ""), ("", &*client), (&*id, &*client)] {
        assert_eq!(place(&world, account, &of, ids), Ok(message.local_id));
    }
    for ids in [("", ""), ("77", "0"), ("77", "x")] {
        assert_eq!(place(&world, account, &of, ids), Err(ErrorCode::NotFound));
    }

    world.server.refuse_messages(ME, Some(1));
    let refused = world.engine().release_pin(&account, &of, &pins[0].id);
    assert_eq!(world.answer(refused), Err(ErrorCode::Rejected));
    world.server.refuse_messages(ME, None);
    let request = world.engine().release_pin(&account, &of, &pins[0].id);
    world.answer(request).unwrap();
    assert!(world.engine().take_pins(request).unwrap().is_empty());
    let nothing = world.engine().pin_message(&account, &of, 999, "x");
    assert_eq!(world.answer(nothing), Err(ErrorCode::NotFound));
}

#[test]
fn a_pin_by_someone_else_is_announced() {
    let world = World::new();
    world
        .server
        .add_group(ME, GROUP, "Lớp cũ", &[(ANH, "Đỗ Ngọc Ánh")]);
    let account = world.sign_in(ME);
    let group = ConversationId {
        kind: ConversationKind::Group,
        remote_id: GROUP.into(),
    };
    assert!(
        list(&world, account, &group).is_empty(),
        "the server says so with an error"
    );
    world.engine().take_changes();
    world.server.pin_elsewhere(ME, GROUP, "55", "Lịch thi");
    wait("the news", || {
        let changes = world.engine().take_changes();
        changes.contains(&Change::Reminders(account))
    });
    let pins = list(&world, account, &group);
    assert_eq!(pins[0].message.text, "Lịch thi");
    // It is from before we joined.
    let nowhere = place(&world, account, &group, ("55", "1"));
    assert_eq!(nowhere, Err(ErrorCode::NotFound));
}
