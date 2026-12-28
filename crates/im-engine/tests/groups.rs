//! Members, rights, links, and what changes in the lists.

mod common;

use common::{ANH, World, wait};
use im_engine::{GroupAct, GroupInfo, GroupSetting, Role};
use im_model::{AccountId, ConversationKind, ErrorCode};

const ME: &str = "1000001";
const BINH: &str = "1000003";
const GROUP: &str = "9000001";

fn start() -> (World, AccountId) {
    let world = World::new();
    let friends = [(ANH, "Đỗ Ngọc Ánh"), (BINH, "Trần Bình")];
    world.server.add_user(ME, "An", &friends);
    world
        .server
        .add_group(ME, GROUP, "Lớp cũ", &[(ANH, "Đỗ Ngọc Ánh")]);
    let account = world.sign_in(ME);
    wait("the groups", || {
        names(&world, account).contains(&"Lớp cũ".into())
    });
    (world, account)
}

/// Of the groups.
fn names(world: &World, account: AccountId) -> Vec<String> {
    let contacts = world.engine().contacts(&account);
    let groups = contacts
        .iter()
        .filter(|contact| contact.id.kind == ConversationKind::Group);
    groups.map(|contact| contact.name.clone()).collect()
}

fn group(world: &World, account: AccountId, id: &str) -> Result<GroupInfo, ErrorCode> {
    let request = world.engine().load_group(&account, id);
    world.answer(request)?;
    Ok(world.engine().take_group(request).unwrap())
}

fn act(world: &World, account: AccountId, act: GroupAct) -> Result<(), ErrorCode> {
    world.answer(world.engine().group_act(&account, GROUP, act))
}

#[test]
fn an_owner_arranges_a_group() {
    let (world, account) = start();
    let info = group(&world, account, GROUP).unwrap();
    assert_eq!(
        (info.role, info.members.len(), info.total),
        (Role::Owner, 2, 2)
    );

    act(&world, account, GroupAct::Rename("Lớp 12A".into())).unwrap();
    assert_eq!(
        names(&world, account),
        ["Lớp 12A"],
        "the moment it is answered"
    );

    act(&world, account, GroupAct::Add(vec![BINH.into()])).unwrap();
    let stranger = GroupAct::Add(vec!["1000099".into()]);
    assert_eq!(act(&world, account, stranger), Err(ErrorCode::Rejected));
    act(&world, account, GroupAct::Promote(BINH.into())).unwrap();
    let info = group(&world, account, GROUP).unwrap();
    let who: Vec<_> = info.members.iter().map(|m| (&*m.id, m.role)).collect();
    assert_eq!(
        who,
        [(ME, Role::Owner), (BINH, Role::Deputy), (ANH, Role::Member)]
    );
    act(&world, account, GroupAct::Demote(BINH.into())).unwrap();
    act(&world, account, GroupAct::Remove(BINH.into())).unwrap();

    act(
        &world,
        account,
        GroupAct::Set(GroupSetting::NamesLocked, true),
    )
    .unwrap();
    act(&world, account, GroupAct::OpenLink).unwrap();
    let info = group(&world, account, GROUP).unwrap();
    assert!(info.has(GroupSetting::NamesLocked) && info.has(GroupSetting::HistoryShared));
    assert!(info.link.starts_with("https://zalo.me/g/") && info.members.len() == 2);
    act(&world, account, GroupAct::CloseLink).unwrap();
    assert_eq!(group(&world, account, GROUP).unwrap().link, "");

    act(&world, account, GroupAct::HandOver(ANH.into())).unwrap();
    assert_eq!(group(&world, account, GROUP).unwrap().role, Role::Member);
    let refused = act(&world, account, GroupAct::Rename("Khác".into()));
    assert_eq!(refused, Err(ErrorCode::Rejected));
}

#[test]
fn the_picture_of_a_group_is_replaced() {
    let (world, account) = start();
    let picture = b"\xff\xd8 any bytes \r\n in between \xff\xd9".to_vec();
    act(&world, account, GroupAct::SetPicture(picture)).unwrap();
    let info = group(&world, account, GROUP).unwrap();
    assert!(
        info.avatar.ends_with("files/group-picture"),
        "{}",
        info.avatar
    );
}

#[test]
fn whoever_waits_is_let_in() {
    let (world, account) = start();
    world.server.knock(ME, GROUP, "1000009", "Vy");
    let info = group(&world, account, GROUP).unwrap();
    assert_eq!(info.waiting[0].name, "Vy");
    let person = "1000009".to_owned();
    act(&world, account, GroupAct::Answer { person, yes: true }).unwrap();
    let info = group(&world, account, GROUP).unwrap();
    assert_eq!((info.waiting.len(), info.members.len()), (0, 3));
}

#[test]
fn whoever_is_blocked_leaves_and_can_be_unblocked() {
    let (world, account) = start();
    let before = group(&world, account, GROUP).unwrap();
    assert!(before.blocked.is_empty());
    let last = before.members.last().unwrap().clone();
    act(&world, account, GroupAct::Block(last.id.clone())).unwrap();
    let info = group(&world, account, GROUP).unwrap();
    assert_eq!(info.members.len(), before.members.len() - 1);
    assert_eq!(
        (&info.blocked[0].id, &info.blocked[0].name),
        (&last.id, &last.name)
    );
    act(&world, account, GroupAct::Unblock(last.id)).unwrap();
    assert!(group(&world, account, GROUP).unwrap().blocked.is_empty());
}

#[test]
fn an_invitation_is_taken_or_declined() {
    let (world, account) = start();
    for (id, name, approval) in [
        ("901", "Bơi", false),
        ("902", "Chạy", false),
        ("903", "Đọc", true),
    ] {
        world.server.invite(ME, id, name, "Ánh", approval);
    }
    let engine = world.engine();
    let list = || {
        let request = engine.load_invitations(&account);
        world.answer(request).unwrap();
        let list = engine.take_invitations(request).unwrap();
        list.into_iter()
            .map(|one| (one.name, one.by, one.waits))
            .collect::<Vec<_>>()
    };
    let one = |name: &str, waits| (name.to_owned(), "Ánh".to_owned(), waits);
    assert_eq!(
        list(),
        [one("Bơi", false), one("Chạy", false), one("Đọc", false)]
    );
    let answer = |id, yes| world.answer(engine.answer_invitation(&account, id, yes));
    assert_eq!(answer("901", true), Ok(()));
    assert_eq!(answer("902", false), Ok(()));
    assert_eq!(answer("903", true), Err(ErrorCode::Waiting));
    assert_eq!(list(), [one("Đọc", true)]);
    assert_eq!(group(&world, account, "901").unwrap().name, "Bơi");
    assert_eq!(group(&world, account, "902"), Err(ErrorCode::NotFound));
}

#[test]
fn a_group_is_made_and_left() {
    let (world, account) = start();
    let people = [ANH.to_owned(), BINH.to_owned()];
    let request = world.engine().create_group(&account, "Đi biển", &people);
    world.answer(request).unwrap();
    let id = world.engine().take_created(request).unwrap();
    assert!(names(&world, account).contains(&"Đi biển".into()));
    assert_eq!(
        group(&world, account, &id.remote_id).unwrap().members.len(),
        3
    );

    let leave = GroupAct::Leave { silently: true };
    let request = world.engine().group_act(&account, &id.remote_id, leave);
    world.answer(request).unwrap();
    assert_eq!(names(&world, account), ["Lớp cũ"]);
    assert_eq!(
        group(&world, account, &id.remote_id),
        Err(ErrorCode::NotFound)
    );
}

#[test]
fn a_link_leads_into_a_group() {
    let (world, account) = start();
    let (open, guarded) = ("https://zalo.me/g/open1", "https://zalo.me/g/guarded1");
    world
        .server
        .offer_group(ME, open, "9000005", "Hội sách", false);
    world
        .server
        .offer_group(ME, guarded, "9000006", "Hội kín", true);
    let request = world.engine().look_at_link(&account, open);
    world.answer(request).unwrap();
    assert_eq!(world.engine().take_group(request).unwrap().name, "Hội sách");
    assert!(
        !names(&world, account).contains(&"Hội sách".into()),
        "only looked at"
    );
    let join = |link| world.answer(world.engine().join_group(&account, link));
    assert_eq!(join(open), Ok(()));
    assert!(names(&world, account).contains(&"Hội sách".into()));
    assert_eq!(join(guarded), Err(ErrorCode::Waiting));
    assert_eq!(join("https://zalo.me/g/none"), Err(ErrorCode::NotFound));
}
