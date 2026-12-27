//! Finding people, friend requests, and names of our own.

mod common;

use common::{ANH, World, wait, with};
use im_engine::FriendAct;
use im_model::{AccountId, ErrorCode, FriendRequests, Person};

const ME: &str = "1000001";
const VY: &str = "1000009";

fn start() -> (World, AccountId) {
    let world = World::new();
    world
        .server
        .add_stranger(ME, VY, "Võ Tường Vy", "0900000009");
    let account = world.sign_in(ME);
    wait("the contacts", || {
        names(&world, account).contains(&"Đỗ Ngọc Ánh".into())
    });
    (world, account)
}

fn names(world: &World, account: AccountId) -> Vec<String> {
    let contacts = world.engine().contacts(&account);
    contacts
        .iter()
        .map(|contact| contact.name.clone())
        .collect()
}

fn person(world: &World, account: AccountId, id: &str) -> Person {
    let request = world.engine().load_person(&account, id);
    world.answer(request).unwrap();
    world.engine().take_person(request).unwrap().unwrap()
}

fn requests(world: &World, account: AccountId) -> FriendRequests {
    let request = world.engine().load_friend_requests(&account);
    world.answer(request).unwrap();
    world.engine().take_friend_requests(request).unwrap()
}

#[test]
fn someone_is_found_and_asked() {
    let (world, account) = start();
    let find = |phone| {
        let request = world.engine().find_person(&account, phone);
        world
            .answer(request)
            .map(|()| world.engine().take_person(request).unwrap())
    };
    let found = find("0900 000 009").unwrap().unwrap();
    assert_eq!(
        (&*found.id, &*found.name, found.is_friend),
        (VY, "Võ Tường Vy", false)
    );
    assert_eq!(find("0900000001"), Ok(None));
    assert_eq!(find("09"), Err(ErrorCode::Rejected));

    let act = |act| world.answer(world.engine().befriend(&account, VY, act));
    act(FriendAct::Ask("Chào Vy".into())).unwrap();
    let sent = requests(&world, account).sent;
    assert_eq!((&*sent[0].person.id, &*sent[0].message), (VY, "Chào Vy"));
    act(FriendAct::TakeBack).unwrap();
    assert!(requests(&world, account).sent.is_empty());
}

#[test]
fn a_request_arrives_and_is_accepted() {
    let (world, account) = start();
    world.server.ask_friend(ME, VY, "Mình là Vy");
    wait("the request", || {
        requests(&world, account).received.len() == 1
    });
    assert_eq!(requests(&world, account).received[0].message, "Mình là Vy");
    let accept = world.engine().befriend(&account, VY, FriendAct::Accept);
    world.answer(accept).unwrap();
    assert!(
        names(&world, account).contains(&"Võ Tường Vy".into()),
        "the moment it is answered"
    );
    assert!(requests(&world, account).received.is_empty());
    assert!(person(&world, account, VY).is_friend);
}

#[test]
fn a_friend_is_renamed_blocked_and_removed() {
    let (world, account) = start();
    world.server.push(ME, ANH, "chào");
    wait("the message", || world.info(account).unread == 1);
    let act = |act| {
        world
            .answer(world.engine().befriend(&account, ANH, act))
            .unwrap()
    };
    act(FriendAct::Rename("Cô Ánh".into()));
    assert!(names(&world, account).contains(&"Cô Ánh".into()));
    assert_eq!(world.engine().conversations(&account)[0].title, "Cô Ánh");
    let shown = person(&world, account, ANH);
    assert_eq!((&*shown.name, &*shown.own_name), ("Cô Ánh", "Đỗ Ngọc Ánh"));
    act(FriendAct::Rename(String::new()));
    assert!(names(&world, account).contains(&"Đỗ Ngọc Ánh".into()));

    act(FriendAct::Block);
    assert!(person(&world, account, ANH).is_blocked);
    act(FriendAct::Unblock);
    assert!(!person(&world, account, ANH).is_blocked);

    act(FriendAct::Remove);
    assert!(!names(&world, account).contains(&"Đỗ Ngọc Ánh".into()));
    let list = world.engine().conversations(&account);
    assert_eq!(
        (list[0].id.clone(), &*list[0].title),
        (with(ANH), "Đỗ Ngọc Ánh"),
        "the messages stay"
    );
}
