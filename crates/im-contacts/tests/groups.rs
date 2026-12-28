mod common;

use common::{Answer, client, start};
use im_contacts::{GroupAct, create_group, group_act, join, load_group, look_at_link};
use im_model::{ErrorCode, GroupSetting, Role};
use serde_json::{Value, json};

const INFO: &str = "/api/group/getmg-v2";
const MEMBERS: &str = "/api/social/group/members";
const LINK: &str = "/api/group/link/detail";
const WAITING: &str = "/api/group/pending-mems/list";
const ME: &str = "1000001";

fn group(owner: &str, deputies: &[&str], setting: &Value) -> Answer {
    Answer::Data(json!({"gridInfoMap": {"9": {
        "name": "Lớp cũ", "avt": "https://a.zdn.vn/g", "desc": "Hẹn nhau", "creatorId": owner,
        "adminIds": deputies, "memVerList": ["1000003_0", "1000002_0", "1000001_0"], "totalMember": 3,
        "setting": setting,
    }}}))
}

fn profiles() -> Answer {
    let one = |name: &str| json!({"displayName": name, "zaloName": name, "avatar": ""});
    Answer::Data(
        json!({"profiles": {"1000001": one("Minh"), "1000002": one("Ánh"), "1000003": one("Bình")}}),
    )
}

#[tokio::test]
async fn a_group_tells_who_is_who() {
    let (fake, session) = start().await;
    fake.answer(
        INFO,
        group(
            "1000002",
            &[ME],
            &json!({"joinAppr": 1, "signAdminMsg": 1, "lockSendMsg": 0}),
        ),
    );
    fake.answer(MEMBERS, profiles());
    fake.answer(
        LINK,
        Answer::Data(json!({"enabled": 1, "link": "https://zalo.me/g/abc"})),
    );
    fake.answer(
        WAITING,
        Answer::Data(json!({"time": 1, "users": [{"uid": "1000009", "dpn": "Vy", "avatar": ""}]})),
    );
    let info = load_group(&client(), &session, "9").await.unwrap();
    assert_eq!(
        (&*info.name, &*info.about, info.total),
        ("Lớp cũ", "Hẹn nhau", 3)
    );
    let who: Vec<_> = info.members.iter().map(|m| (&*m.name, m.role)).collect();
    assert_eq!(
        who,
        [
            ("Ánh", Role::Owner),
            ("Minh", Role::Deputy),
            ("Bình", Role::Member)
        ]
    );
    assert_eq!(info.role, Role::Deputy);
    assert_eq!(
        info.settings,
        [GroupSetting::AdminsMarked, GroupSetting::JoinApproval]
    );
    assert_eq!(info.link, "https://zalo.me/g/abc");
    assert_eq!(
        (&*info.waiting[0].id, &*info.waiting[0].name),
        ("1000009", "Vy")
    );
}

#[tokio::test]
async fn an_ordinary_member_sees_less_but_enough() {
    let (fake, session) = start().await;
    fake.answer(INFO, group("1000002", &[], &json!({"joinAppr": 1})));
    fake.answer(MEMBERS, profiles());
    fake.answer(LINK, Answer::Error(1));
    let info = load_group(&client(), &session, "9").await.unwrap();
    assert_eq!(
        (info.role, &*info.link, info.waiting.len()),
        (Role::Member, "", 0)
    );
    assert!(fake.bodies(WAITING).is_empty(), "it would be refused");
    let nothing = load_group(&client(), &session, "8").await;
    assert_eq!(nothing, Err(ErrorCode::NotFound));
}

#[tokio::test]
async fn every_act_goes_to_its_address() {
    let (fake, session) = start().await;
    let device = "device-0001";
    let two = || vec!["7".to_owned(), "8".to_owned()];
    let cases = [
        (
            GroupAct::Add(two()),
            "/api/group/invite/v2",
            json!({"grid": "9", "members": ["7", "8"], "memberTypes": [-1, -1], "imei": device, "clientLang": "vi"}),
        ),
        (
            GroupAct::Remove("7".into()),
            "/api/group/kickout",
            json!({"grid": "9", "members": ["7"], "imei": device}),
        ),
        (
            GroupAct::Rename(" Mới ".into()),
            "/api/group/updateinfo",
            json!({"grid": "9", "gname": "Mới", "imei": device}),
        ),
        (
            GroupAct::Promote("7".into()),
            "/api/group/admins/add",
            json!({"grid": "9", "members": ["7"], "imei": device}),
        ),
        (
            GroupAct::Demote("7".into()),
            "/api/group/admins/remove",
            json!({"grid": "9", "members": ["7"], "imei": device}),
        ),
        (
            GroupAct::HandOver("7".into()),
            "/api/group/change-owner",
            json!({"grid": "9", "newAdminId": "7", "imei": device, "language": "vi"}),
        ),
        (
            GroupAct::Leave { silently: true },
            "/api/group/leave",
            json!({"grids": ["9"], "imei": device, "silent": 1, "language": "vi"}),
        ),
        (
            GroupAct::Dissolve,
            "/api/group/disperse",
            json!({"grid": "9", "imei": device}),
        ),
        (
            GroupAct::OpenLink,
            "/api/group/link/new",
            json!({"grid": "9", "imei": device}),
        ),
        (
            GroupAct::CloseLink,
            "/api/group/link/disable",
            json!({"grid": "9"}),
        ),
        (
            GroupAct::Answer {
                person: "7".into(),
                yes: true,
            },
            "/api/group/pending-mems/review",
            json!({"grid": "9", "members": ["7"], "isApprove": 1}),
        ),
    ];
    for (act, path, body) in cases {
        fake.answer(path, Answer::Data(json!("")));
        group_act(&client(), &session, "9", &act).await.unwrap();
        assert_eq!(fake.bodies(path), [body], "{act:?}");
    }
    // Whoever is blocked has to go as well, if that has not happened already.
    let person = json!({"grid": "9", "members": ["7"]});
    let block = "/api/group/blockedmems/add";
    fake.answer(block, Answer::Data(json!("")));
    fake.answer("/api/group/kickout", Answer::Error(165));
    let done = group_act(&client(), &session, "9", &GroupAct::Block("7".into())).await;
    assert_eq!(done, Ok(()));
    assert_eq!(fake.bodies(block), std::slice::from_ref(&person));
    assert_eq!(fake.bodies("/api/group/kickout").len(), 2);
    let unblock = "/api/group/blockedmems/remove";
    fake.answer(unblock, Answer::Data(json!("")));
    let done = group_act(&client(), &session, "9", &GroupAct::Unblock("7".into())).await;
    assert_eq!((done, fake.bodies(unblock)), (Ok(()), vec![person]));

    let nameless = GroupAct::Rename("  ".into());
    let refused = group_act(&client(), &session, "9", &nameless).await;
    assert_eq!(refused, Err(ErrorCode::Rejected));
}

#[tokio::test]
async fn whoever_could_not_be_added_is_not_passed_over() {
    let (fake, session) = start().await;
    let path = "/api/group/invite/v2";
    let add = GroupAct::Add(vec!["7".into(), "8".into()]);
    for (left_out, expected) in [
        (json!([]), Ok(())),
        (json!(["8"]), Err(ErrorCode::Partly)),
        (json!(["7", "8"]), Err(ErrorCode::Rejected)),
    ] {
        fake.answer(
            path,
            Answer::Data(json!({"errorMembers": left_out, "error_data": {}})),
        );
        assert_eq!(group_act(&client(), &session, "9", &add).await, expected);
    }
    let path = "/api/group/pending-mems/review";
    let yes = GroupAct::Answer {
        person: "7".into(),
        yes: true,
    };
    for (code, expected) in [
        (0, Ok(())),
        (178, Ok(())),
        (170, Ok(())),
        (166, Err(ErrorCode::Rejected)),
    ] {
        fake.answer(path, Answer::Data(json!({"7": code})));
        assert_eq!(
            group_act(&client(), &session, "9", &yes).await,
            expected,
            "{code}"
        );
    }
}

#[tokio::test]
async fn one_setting_changes_and_the_others_stay() {
    let (fake, session) = start().await;
    let setting = json!({"blockName": 1, "signAdminMsg": 1, "joinAppr": 0, "lockViewMember": 1, "bannFeature": 2, "addMemberOnly": 1});
    fake.answer(INFO, group(ME, &[], &setting));
    let path = "/api/group/setting/update";
    fake.answer(path, Answer::Data(json!("")));
    let act = GroupAct::Set(GroupSetting::JoinApproval, true);
    group_act(&client(), &session, "9", &act).await.unwrap();
    assert_eq!(
        fake.bodies(path),
        [json!({
            "blockName": 1, "signAdminMsg": 1, "setTopicOnly": 0, "enableMsgHistory": 0, "joinAppr": 1,
            "lockCreatePost": 0, "lockCreatePoll": 0, "lockSendMsg": 0, "lockViewMember": 1, "bannFeature": 2,
            "dirtyMedia": 0, "banDuration": 0, "blocked_members": [], "grid": "9", "imei": "device-0001",
        })]
    );
    fake.answer(INFO, Answer::Status(503));
    let blind = group_act(&client(), &session, "9", &act).await;
    assert_eq!(blind, Err(ErrorCode::Network));
    assert_eq!(fake.bodies(path).len(), 1, "nothing is guessed");
}

#[tokio::test]
async fn a_group_is_created() {
    let (fake, session) = start().await;
    let path = "/api/group/create/v2";
    fake.answer(
        path,
        Answer::Data(json!({"groupId": "55", "sucessMembers": ["7"], "errorMembers": ["8"]})),
    );
    let people = ["7".to_owned(), "8".to_owned()];
    let id = create_group(&client(), &session, 5, "Đi biển", &people).await;
    assert_eq!(id.as_deref(), Ok("55"));
    assert_eq!(
        fake.bodies(path),
        [json!({
            "clientId": 5, "gname": "Đi biển", "gdesc": null, "members": ["7", "8"], "membersTypes": [-1, -1],
            "nameChanged": 1, "createLink": 1, "clientLang": "vi", "imei": "device-0001", "zsource": 601,
        })]
    );
    let alone = create_group(&client(), &session, 6, "Đi biển", &[]).await;
    assert_eq!(alone, Err(ErrorCode::Rejected));
}

#[tokio::test]
async fn a_link_is_looked_at_before_joining() {
    let (fake, session) = start().await;
    let path = "/api/group/link/ginfo";
    fake.answer(
        path,
        Answer::Data(json!({"groupId": "55", "name": "Hội sách", "desc": "", "creatorId": "7", "adminIds": [],
            "avt": "", "totalMember": 20, "setting": {"joinAppr": 1},
            "currentMems": [{"id": "7", "dName": "Hoa", "zaloName": "Hoa", "avatar": ""}]})),
    );
    let link = "https://zalo.me/g/abc123";
    let info = look_at_link(&client(), &session, link).await.unwrap();
    assert_eq!((&*info.id, &*info.name, info.total), ("55", "Hội sách", 20));
    assert_eq!(
        (&*info.members[0].name, info.members[0].role),
        ("Hoa", Role::Owner)
    );
    assert!(info.has(GroupSetting::JoinApproval));
    let elsewhere = look_at_link(&client(), &session, "https://zalo.me.evil.example/g/a").await;
    assert_eq!(elsewhere, Err(ErrorCode::Rejected));
    assert_eq!(fake.bodies(path).len(), 1);

    let path = "/api/group/link/join";
    for (answer, expected) in [
        (Answer::Data(json!("")), Ok(())),
        // It has to be approved first.
        (Answer::Error(240), Err(ErrorCode::Waiting)),
        (Answer::Error(178), Ok(())),
        (Answer::Error(227), Err(ErrorCode::NotFound)),
        (Answer::Error(1), Err(ErrorCode::Rejected)),
    ] {
        fake.answer(path, answer);
        assert_eq!(join(&client(), &session, link).await, expected);
    }
}
