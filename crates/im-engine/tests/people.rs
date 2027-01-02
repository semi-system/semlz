//! Finding people, friend requests, and names of our own.

mod common;

use common::{ANH, World, wait, with};
use im_engine::{AccountStatus, FriendAct, OwnChange};
use im_model::{
    AccountId, ConversationId, ConversationKind, ErrorCode, FriendRequests, Gender, Person,
};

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
fn those_who_are_no_friends_have_faces_too() {
    let (world, account) = start();
    let face = "https://s160-ava-talk.zadn.vn/a.jpg";
    world.server.set_avatar(ME, face);
    // Somebody else's message in a group, from a person we never wrote with.
    world
        .server
        .push_in_group(ME, "9000001", VY, "Chào cả nhóm");
    let group = ConversationId {
        kind: ConversationKind::Group,
        remote_id: "9000001".into(),
    };
    wait("the group", || {
        let rows = world.open(account, &group);
        rows.last()
            .is_some_and(|row| row.sender_id == VY && row.sender_avatar == face)
    });
    assert!(!names(&world, account).contains(&"Võ Tường Vy".into()));

    world.server.add_stranger(ME, "1000010", "Báo Mới", "");
    world.server.push(ME, "1000010", "Tin sáng");
    let shown = || {
        let list = world.engine().conversations(&account);
        list.iter()
            .find(|one| one.id == with("1000010"))
            .map(|one| one.avatar.clone())
    };
    wait("the face", || shown().as_deref() == Some(face));
    // Nobody has become a friend by that.
    assert!(!names(&world, account).contains(&"Báo Mới".into()));
}

#[test]
fn faces_are_asked_for_again_once_there_is_a_connection() {
    let (mut world, account) = start();
    let (before, after) = ("https://a.zdn.vn/1.jpg", "https://a.zdn.vn/2.jpg");
    world.server.set_avatar(ME, before);
    world.server.push(ME, VY, "Chào");
    let face = |world: &World| {
        let list = world.engine().conversations(&account);
        let found = list.iter().find(|one| one.id == with(VY));
        found.map(|one| one.avatar.clone())
    };
    wait("the face", || face(&world).as_deref() == Some(before));

    // The computer has started before its network.
    world.stop();
    world.server.set_avatar(ME, after);
    world.server.go_away(true);
    world.start();
    world.wait_status(account, AccountStatus::Offline);
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(face(&world).as_deref(), Some(before));
    world.server.go_away(false);
    wait("the new face", || face(&world).as_deref() == Some(after));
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
fn our_own_name_is_learned_if_signing_in_does_not_tell_it() {
    let world = World::new();
    world.server.hide_name_at_login(ME);
    // Waits until the account is there under its name.
    let account = world.sign_in(ME);
    assert_eq!(world.info(account).display_name, "An");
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
    // Also over what they wrote before, and over what comes with the name that they use themselves.
    world.server.push(ME, ANH, "xong chưa");
    wait("one name for all", || {
        let rows = world.open(account, &with(ANH));
        let names = rows.iter().map(|row| &*row.sender_name);
        rows.len() == 2 && names.eq(["Cô Ánh"; 2])
    });
    // In the list as well, where only the latest of a group is seen.
    world
        .server
        .push_in_group(ME, "9000001", ANH, "Chào cả nhóm");
    wait("the group in the list", || {
        let list = world.engine().conversations(&account);
        let group = list.iter().find(|one| one.id.remote_id == "9000001");
        group.is_some_and(|group| group.preview_sender == "Cô Ánh")
    });
    let shown = person(&world, account, ANH);
    assert_eq!((&*shown.name, &*shown.own_name), ("Cô Ánh", "Đỗ Ngọc Ánh"));
    act(FriendAct::Rename(String::new()));
    assert!(names(&world, account).contains(&"Đỗ Ngọc Ánh".into()));

    act(FriendAct::Block);
    assert!(person(&world, account, ANH).is_blocked);
    let blocked = || {
        let request = world.engine().load_blocked(&account);
        world.answer(request).unwrap();
        let people = world.engine().take_members(request).unwrap();
        people.into_iter().map(|one| one.name).collect::<Vec<_>>()
    };
    assert_eq!(blocked(), ["Đỗ Ngọc Ánh"]);
    act(FriendAct::Unblock);
    assert!(!person(&world, account, ANH).is_blocked);
    assert!(blocked().is_empty());

    act(FriendAct::Remove);
    assert!(!names(&world, account).contains(&"Đỗ Ngọc Ánh".into()));
    let list = world.engine().conversations(&account);
    let anh = list.iter().find(|one| one.id == with(ANH));
    assert_eq!(anh.expect("the messages stay").title, "Đỗ Ngọc Ánh");
}

#[test]
fn an_official_account_is_refused_and_silent() {
    let (mut world, account) = start();
    world.server.push(ME, ANH, "khuyến mãi");
    wait("the message", || world.info(account).unread == 1);
    let act = |world: &World, act| {
        let request = world.engine().befriend(&account, ANH, act);
        world.answer(request).unwrap();
    };
    let state = |world: &World| {
        let silent = world.engine().conversations(&account)[0].muted_until_ms > 0;
        (person(world, account, ANH).is_blocked, silent)
    };
    assert_eq!(state(&world), (false, false));
    act(&world, FriendAct::BlockOfficial);
    assert_eq!(state(&world), (true, true));
    // The service does not say so again.
    world.restart();
    world.wait_status(account, AccountStatus::Online);
    assert_eq!(state(&world), (true, true));
    act(&world, FriendAct::UnblockOfficial);
    assert_eq!(state(&world), (false, false));
}

#[test]
fn our_own_profile_is_read_and_changed() {
    let (mut world, account) = start();
    let answer = |world: &World, request| {
        let answer = world.answer(request);
        answer.map(|()| world.engine().take_person(request).unwrap().unwrap())
    };
    let me = answer(&world, world.engine().load_me(&account)).unwrap();
    assert_eq!((&*me.own_name, &*me.birthday), ("An", "01/02/1990"));

    let who = OwnChange::Who {
        name: "An Nguyễn".into(),
        birthday: "3/4/1991".into(),
        gender: Gender::Female,
    };
    let me = answer(&world, world.engine().change_me(&account, who)).unwrap();
    assert_eq!((&*me.birthday, me.gender), ("03/04/1991", Gender::Female));
    assert_eq!(world.info(account).display_name, "An Nguyễn");
    let words = OwnChange::About("Đi vắng".into());
    let me = answer(&world, world.engine().change_me(&account, words)).unwrap();
    assert_eq!(me.about, "Đi vắng");
    let picture = OwnChange::Picture(vec![1, 2, 3], 640);
    let me = answer(&world, world.engine().change_me(&account, picture)).unwrap();
    assert!(me.avatar.ends_with("own-picture"), "{}", me.avatar);
    assert_eq!(world.info(account).avatar, me.avatar);

    // One from before is taken again, and the other one deleted.
    world.server.add_own_picture(ME, "5", "https://x/5.jpg");
    let pictures = |world: &World| {
        let request = world.engine().load_my_pictures(&account);
        world.answer(request).unwrap();
        let pictures = world.engine().take_my_pictures(request).unwrap();
        pictures.into_iter().map(|one| one.id).collect::<Vec<_>>()
    };
    assert_eq!(pictures(&world), ["5", "new"]);
    let again = OwnChange::PictureAgain("new".into());
    let me = answer(&world, world.engine().change_me(&account, again)).unwrap();
    assert!(me.avatar.ends_with("own-picture"), "{}", me.avatar);
    assert_eq!(pictures(&world), ["new", "5"]);
    let forget = OwnChange::ForgetPicture("5".into());
    answer(&world, world.engine().change_me(&account, forget)).unwrap();
    assert_eq!(pictures(&world), ["new"]);

    world.server.refuse_messages(ME, Some(1));
    let words = OwnChange::About("Không".into());
    let refused = answer(&world, world.engine().change_me(&account, words));
    assert_eq!(refused, Err(ErrorCode::Rejected));
    // It is there before the service can be asked.
    world.server.expire(ME);
    world.restart();
    assert_eq!(world.info(account).display_name, "An Nguyễn");
    wait("the picture", || world.info(account).avatar == me.avatar);
    assert!(!names(&world, account).contains(&String::new()));
}
