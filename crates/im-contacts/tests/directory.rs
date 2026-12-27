mod common;

use common::{Answer, client, start};
use im_contacts::Directory;
use im_model::{Contact, ConversationId, ConversationKind, ErrorCode, OWN_NOTES};
use serde_json::{Value, json};

const FRIENDS: &str = "/api/social/friend/getfriends";
const GROUP_LIST: &str = "/api/group/getlg/v4";
const GROUP_INFO: &str = "/api/group/getmg-v2";

fn fixture(name: &str) -> Value {
    let path = format!(
        "{}/../../docs/protocol/fixtures/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Both halves in one.
async fn fetch_directory(
    http: &im_transport::HttpClient,
    session: &im_transport::AuthorizedSession,
) -> Result<Vec<Contact>, ErrorCode> {
    let Directory { friends, groups } = im_contacts::fetch_directory(http, session).await?;
    Ok([friends, groups].into_iter().flatten().flatten().collect())
}

fn entry(kind: ConversationKind, id: &str, name: &str, avatar: &str) -> Contact {
    let id = ConversationId {
        kind,
        remote_id: id.into(),
    };
    Contact {
        id,
        name: name.into(),
        avatar: avatar.into(),
    }
}

#[tokio::test]
async fn merges_friends_and_groups() {
    let (fake, session) = start().await;
    fake.answer(FRIENDS, Answer::Data(fixture("friends")));
    fake.answer(
        GROUP_LIST,
        Answer::Data(json!({"gridVerMap": {"2000001": "5", "2000002": "1", "2000003": "2"}})),
    );
    fake.answer(GROUP_INFO, Answer::Data(fixture("groups")));

    let mut directory = fetch_directory(&client(), &session).await.unwrap();
    directory.sort_by(|a, b| a.id.cmp(&b.id));

    use ConversationKind::{Direct, Group};
    assert_eq!(
        directory,
        [
            entry(Direct, "1000002", "Chị Ánh", "https://a.zdn.vn/2"),
            entry(Direct, "1000003", "Lê Phượng", ""),
            entry(Group, "2000001", "Nhóm Thử", "https://a.zdn.vn/g"),
        ],
        "nameless entries and groups we left are not listed"
    );
    assert_eq!(fake.bodies(FRIENDS)[0]["count"], 20000);
    let request: Value =
        serde_json::from_str(fake.bodies(GROUP_INFO)[0]["gridVerMap"].as_str().unwrap()).unwrap();
    assert_eq!(request, json!({"2000001": 0, "2000002": 0, "2000003": 0}));
}

#[tokio::test]
async fn the_friend_list_may_be_wrapped() {
    let (fake, session) = start().await;
    fake.answer(
        FRIENDS,
        Answer::Data(json!({"friends": fixture("friends")})),
    );
    fake.answer(GROUP_LIST, Answer::Data(json!({"gridVerMap": {}})));
    assert_eq!(fetch_directory(&client(), &session).await.unwrap().len(), 2);
    assert!(fake.bodies(GROUP_INFO).is_empty(), "no groups, no question");
}

#[tokio::test]
async fn many_groups_are_asked_for_in_portions() {
    let (fake, session) = start().await;
    let versions: serde_json::Map<_, _> = (0..120)
        .map(|n| (format!("20{n:03}"), json!("1")))
        .collect();
    fake.answer(FRIENDS, Answer::Data(json!([])));
    fake.answer(GROUP_LIST, Answer::Data(json!({"gridVerMap": versions})));
    fake.answer(GROUP_INFO, Answer::Data(json!({"gridInfoMap": {}})));
    fetch_directory(&client(), &session).await.unwrap();
    let sizes = fake
        .bodies(GROUP_INFO)
        .iter()
        .map(|body| {
            serde_json::from_str::<Value>(body["gridVerMap"].as_str().unwrap())
                .unwrap()
                .as_object()
                .unwrap()
                .len()
        })
        .collect::<Vec<_>>();
    assert_eq!(sizes, [50, 50, 20]);
}

#[tokio::test]
async fn one_failing_half_still_returns_the_other() {
    let (fake, session) = start().await;
    fake.answer(FRIENDS, Answer::Status(503));
    fake.answer(
        GROUP_LIST,
        Answer::Data(json!({"gridVerMap": {"2000001": "1"}})),
    );
    fake.answer(GROUP_INFO, Answer::Data(fixture("groups")));
    assert_eq!(fetch_directory(&client(), &session).await.unwrap().len(), 1);

    fake.answer(FRIENDS, Answer::Data(fixture("friends")));
    fake.answer(GROUP_LIST, Answer::Error(1));
    assert_eq!(fetch_directory(&client(), &session).await.unwrap().len(), 2);

    fake.answer(FRIENDS, Answer::Error(1));
    assert_eq!(
        fetch_directory(&client(), &session).await,
        Err(ErrorCode::Rejected)
    );
}

#[tokio::test]
async fn an_expired_session_is_never_hidden() {
    let (fake, session) = start().await;
    fake.answer(FRIENDS, Answer::Data(fixture("friends")));
    fake.answer(GROUP_LIST, Answer::Error(600));
    assert_eq!(
        fetch_directory(&client(), &session).await,
        Err(ErrorCode::SessionExpired)
    );
}

#[tokio::test]
async fn the_place_for_ones_own_notes_has_a_name_of_ours() {
    let (fake, mut session) = start().await;
    session.notes_id = Some("1000003".into()); // Listed among the friends under another name.
    fake.answer(FRIENDS, Answer::Data(fixture("friends")));
    fake.answer(GROUP_LIST, Answer::Data(json!({"gridVerMap": {}})));
    let directory = fetch_directory(&client(), &session).await.unwrap();
    let notes: Vec<_> = directory
        .iter()
        .filter(|contact| contact.id.remote_id == "1000003")
        .map(|contact| &*contact.name)
        .collect();
    assert_eq!(notes, [OWN_NOTES]);
}

#[tokio::test]
async fn members_have_names_and_pictures() {
    let (fake, session) = start().await;
    let list: Vec<_> = (0..60).map(|n| format!("30{n:02}_17")).collect();
    fake.answer(
        GROUP_INFO,
        Answer::Data(json!({"gridInfoMap": {"2000001": {"memVerList": list}}})),
    );
    let path = "/api/social/group/members";
    fake.answer(path, Answer::Data(json!({"profiles": {
        "3000": {"displayName": "Chị Ánh", "zaloName": "Đỗ Ngọc Ánh", "avatar": "https://a.zdn.vn/0"},
        "3055": {"zaloName": "Phúc"}, "3056": {"zaloName": ""}}})));
    let members = im_contacts::fetch_members(&client(), &session, "2000001")
        .await
        .unwrap();
    use ConversationKind::Direct;
    assert_eq!(
        members,
        [
            entry(Direct, "3000", "Chị Ánh", "https://a.zdn.vn/0"),
            entry(Direct, "3055", "Phúc", "")
        ]
    );
    let asked = fake.bodies(path);
    assert_eq!(
        (asked.len(), &asked[1]["friend_pversion_map"][0]),
        (2, &json!("3050_0"))
    );
}

#[tokio::test]
async fn a_half_that_failed_is_missing_not_empty() {
    let (fake, session) = start().await;
    fake.answer(FRIENDS, Answer::Data(json!([])));
    fake.answer(GROUP_LIST, Answer::Status(503));
    let directory = im_contacts::fetch_directory(&client(), &session)
        .await
        .unwrap();
    assert_eq!((directory.friends, directory.groups), (Some(vec![]), None));
}

#[tokio::test]
async fn our_own_names_for_friends_win() {
    let (fake, session) = start().await;
    fake.answer(FRIENDS, Answer::Data(fixture("friends")));
    fake.answer(GROUP_LIST, Answer::Data(json!({"gridVerMap": {}})));
    let names = json!({"items": [{"userId": "1000002", "alias": "Cô Ánh"}, {"userId": "1000003", "alias": " "}]});
    fake.answer("/api/alias/list", Answer::Data(names));
    let directory = fetch_directory(&client(), &session).await.unwrap();
    let name = |id: &str| {
        directory
            .iter()
            .find(|c| c.id.remote_id == id)
            .unwrap()
            .name
            .clone()
    };
    assert_eq!(
        (name("1000002"), name("1000003")),
        ("Cô Ánh".into(), "Lê Phượng".into())
    );
}
