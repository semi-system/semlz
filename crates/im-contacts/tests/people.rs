mod common;

use common::{Answer, client, start};
use im_contacts::{
    FriendAct, befriend, find_by_phone, friend_requests, groups_with, large_avatar, profile,
};
use im_model::{ErrorCode, Gender};
use serde_json::json;

const FIND: &str = "/api/friend/profile/get";
const RECEIVED: &str = "/api/friend/recommendsv2/list";
const SENT: &str = "/api/friend/requested/list";

#[tokio::test]
async fn someone_is_found_by_their_number_or_not() {
    let (fake, session) = start().await;
    let about = json!({"uid": "1000002", "zalo_name": "Ngọc Ánh", "display_name": "Ngọc Ánh", "avatar": "https://a.zdn.vn/2",
        "status": "Đi vắng", "sdob": "01/02/1990"});
    fake.answer(FIND, Answer::Data(about));
    let found = find_by_phone(&client(), &session, "0900 000 001")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (&*found.id, &*found.name, &*found.about),
        ("1000002", "Ngọc Ánh", "Đi vắng")
    );
    assert_eq!(fake.bodies(FIND)[0]["phone"], "84900000001");
    for code in [216, 219] {
        fake.answer(FIND, Answer::Error(code));
        assert_eq!(
            find_by_phone(&client(), &session, "0900000001").await,
            Ok(None)
        );
    }
    fake.answer(FIND, Answer::Error(221));
    assert!(
        find_by_phone(&client(), &session, "0900000001")
            .await
            .is_err()
    );
    let asked = fake.bodies(FIND).len();
    let half = find_by_phone(&client(), &session, "0900").await;
    assert_eq!(
        (half, fake.bodies(FIND).len()),
        (Err(ErrorCode::Rejected), asked)
    );
}

#[tokio::test]
async fn a_profile_says_how_we_stand() {
    let (fake, session) = start().await;
    let path = "/api/social/friend/getprofiles/v2";
    let about = json!({"userId": "1000002", "displayName": "Chị Ánh", "zaloName": "Ngọc Ánh", "isFr": 1, "isBlocked": 0,
        "gender": 1, "cover": "https://a.zdn.vn/c", "phoneNumber": "84900000001"});
    fake.answer(
        path,
        Answer::Data(json!({"changed_profiles": {"1000002": about}})),
    );
    let person = profile(&client(), &session, "1000002").await.unwrap();
    assert_eq!((&*person.name, &*person.own_name), ("Chị Ánh", "Ngọc Ánh"));
    assert!(person.is_friend && !person.is_blocked);
    assert_eq!(
        (person.gender, &*person.cover, &*person.phone),
        (Gender::Female, "https://a.zdn.vn/c", "84900000001")
    );
    assert!(!person.is_official);
    // An official account has no birthday, whatever is said.
    let about = json!({"userId": "7", "displayName": "Báo Mới", "gender": 0, "sdob": "01/01/1970", "type": 2});
    fake.answer(
        path,
        Answer::Data(json!({"changed_profiles": {"7": about}})),
    );
    let paper = profile(&client(), &session, "7").await.unwrap();
    assert!(paper.is_official);
    assert_eq!((&*paper.birthday, paper.gender), ("", Gender::Unknown));
    let nobody = profile(&client(), &session, "5").await;
    assert_eq!(nobody, Err(ErrorCode::NotFound));
}

#[tokio::test]
async fn a_large_picture_is_extra() {
    let (fake, session) = start().await;
    assert_eq!(large_avatar(&client(), &session, "7").await, "");
    let path = "/api/social/profile/avatar";
    let data = json!({"full_avatar": "https://a.zdn.vn/large", "bk_full_avatar": "https://b.zdn.vn/large"});
    fake.answer(path, Answer::Data(data));
    assert_eq!(
        large_avatar(&client(), &session, "7").await,
        "https://a.zdn.vn/large"
    );
    assert_eq!(fake.bodies(path)[1]["fid"], "7");
}

#[tokio::test]
async fn groups_in_common_are_extra() {
    let (fake, session) = start().await;
    assert!(groups_with(&client(), &session, "7").await.is_empty());
    let path = "/api/friend/group/related";
    fake.answer(
        path,
        Answer::Data(json!({"groupRelateds": {"7": ["91", "92"]}})),
    );
    assert_eq!(groups_with(&client(), &session, "7").await, ["91", "92"]);
    assert_eq!(fake.bodies(path)[1]["friend_ids"], "[\"7\"]");
}

#[tokio::test]
async fn requests_are_told_apart_from_suggestions_and_our_own() {
    let (fake, session) = start().await;
    let item = |id: &str, kind: i64| {
        json!({"recommItemType": 1, "dataInfo": {"userId": id, "displayName": "A", "zaloName": "A",
        "recommType": kind, "recommSrc": 7, "recommInfo": {"message": "Chào"}}})
    };
    fake.answer(
        RECEIVED,
        Answer::Data(json!({"recommItems": [item("1", 1), item("2", 2)]})),
    );
    let sent = json!({"3": {"userId": "3", "displayName": "C", "fReqInfo": {"message": "", "time": -1}},
        "4": {"userId": "4", "displayName": "D", "fReqInfo": {"message": "Hi", "time": 5}}});
    fake.answer(SENT, Answer::Data(sent));
    let both = friend_requests(&client(), &session).await.unwrap();
    assert_eq!(both.suggested.len(), 1);
    let suggested = &both.suggested[0];
    assert_eq!(
        (&*suggested.person.id, suggested.source, suggested.kind),
        ("1", 7, 1)
    );
    assert_eq!(both.received.len(), 1);
    assert_eq!(
        (&*both.received[0].person.id, &*both.received[0].message),
        ("2", "Chào")
    );
    let order: Vec<_> = both.sent.iter().map(|r| &*r.person.id).collect();
    assert_eq!(order, ["4", "3"], "the latest first");

    fake.answer(SENT, Answer::Status(503));
    assert_eq!(
        friend_requests(&client(), &session)
            .await
            .unwrap()
            .received
            .len(),
        1
    );
    fake.answer(RECEIVED, Answer::Status(503));
    assert!(friend_requests(&client(), &session).await.is_err());
}

#[tokio::test]
async fn every_act_goes_to_its_address() {
    let (fake, session) = start().await;
    let device = "device-0001";
    let cases = [
        (
            FriendAct::Ask("Chào chị".into()),
            "/api/friend/sendreq",
            json!({"toid": "7", "msg": "Chào chị", "reqsrc": 30,
            "imei": device, "language": "vi", "srcParams": "{\"uidTo\":\"7\"}"}),
        ),
        (FriendAct::TakeBack, "/api/friend/undo", json!({"fid": "7"})),
        (
            FriendAct::Accept,
            "/api/friend/accept",
            json!({"fid": "7", "language": "vi"}),
        ),
        (FriendAct::Reject, "/api/friend/reject", json!({"fid": "7"})),
        (
            FriendAct::Remove,
            "/api/friend/remove",
            json!({"fid": "7", "imei": device}),
        ),
        (
            FriendAct::Block,
            "/api/friend/block",
            json!({"fid": "7", "imei": device}),
        ),
        (
            FriendAct::Unblock,
            "/api/friend/unblock",
            json!({"fid": "7", "imei": device}),
        ),
        (
            FriendAct::Rename(" Cô Ánh ".into()),
            "/api/alias/update",
            json!({"friendId": "7", "alias": "Cô Ánh", "imei": device}),
        ),
        (
            FriendAct::Rename("  ".into()),
            "/api/alias/remove",
            json!({"friendId": "7"}),
        ),
    ];
    for (act, path, body) in cases {
        fake.answer(path, Answer::Data(json!("")));
        befriend(&client(), &session, "7", &act).await.unwrap();
        assert_eq!(fake.bodies(path), [body], "{act:?}");
    }
    fake.answer("/api/friend/block", Answer::Error(1));
    let refused = befriend(&client(), &session, "7", &FriendAct::Block).await;
    assert_eq!(refused, Err(ErrorCode::Rejected));
}
