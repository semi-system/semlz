//! What a group shares is also what this computer has never heard of.

mod common;

use common::{ANH, World, wait, with};
use im_engine::Shared;
use im_model::{AccountId, ConversationId, ConversationKind, MessageRow};

const LIST: &str = "/api/mediastore/list";

fn group(id: &str) -> ConversationId {
    ConversationId {
        kind: ConversationKind::Group,
        remote_id: id.into(),
    }
}

fn look(world: &World, account: &AccountId, id: &ConversationId, limit: usize) -> Vec<MessageRow> {
    let engine = world.engine();
    let request = engine.load_shared(account, id, Shared::Files, limit);
    world.answer(request).unwrap();
    engine.take_shared(request).unwrap()
}

fn names(rows: &[MessageRow]) -> Vec<&str> {
    let files = rows.iter().map(|row| row.attachment.as_ref().unwrap());
    files.map(|file| file.name.as_str()).collect()
}

#[test]
fn files_of_a_group_come_from_the_service_as_well() {
    let world = World::new();
    world
        .server
        .add_group("1000001", "9", "Nhóm", &[("8", "Chi")]);
    let account = world.sign_in("1000001");
    let nine = group("9");
    let url = world.server.put_file("old", b"old".to_vec());
    for name in ["một.txt", "hai.txt", "ba.txt"] {
        world.server.shelve("1000001", "9", "file", name, &url);
    }
    let id = world.server.shelve("1000001", "9", "file", "bốn.txt", &url);

    let asked = || {
        let requests = world.server.requests();
        requests.iter().filter(|r| r.path == LIST).count()
    };
    // What is here comes at once, and the rest as soon as it is there.
    assert!(look(&world, &account, &nine, 3).is_empty());
    wait("the files", || {
        names(&look(&world, &account, &nine, 3)) == ["bốn.txt", "ba.txt", "hai.txt"]
    });
    assert_eq!(asked(), 2);
    let rows = look(&world, &account, &nine, 9);
    assert!(rows.iter().all(|row| row.local_id < 0));
    assert_eq!(names(&rows), ["bốn.txt", "ba.txt", "hai.txt", "một.txt"]);
    assert_eq!(asked(), 2);
    assert_eq!(rows[0].server_id, Some(id));

    // Two people share nothing at the service.
    assert!(look(&world, &account, &with(ANH), 9).is_empty());
    assert_eq!(asked(), 2);
}

#[test]
fn the_service_is_not_asked_again_after_it_has_refused() {
    let world = World::new();
    world
        .server
        .add_group("1000001", "9", "Nhóm", &[("8", "Chi")]);
    let account = world.sign_in("1000001");
    world.server.refuse_messages("1000001", Some(114));
    let asked = || {
        let requests = world.server.requests();
        requests.iter().filter(|r| r.path == LIST).count()
    };
    assert!(look(&world, &account, &group("9"), 3).is_empty());
    wait("the question", || asked() == 1);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(look(&world, &account, &group("9"), 3).is_empty());
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(asked(), 1);
}
