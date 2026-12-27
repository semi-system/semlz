mod common;

use common::{Answer, client, start};
use im_contacts::{fetch_arrangement, mute, set_label, set_pinned};
use im_model::{ConversationId, ConversationKind, ErrorCode};
use serde_json::{Value, json};

const PINS: &str = "/api/pinconvers/list";
const PIN: &str = "/api/pinconvers/updatev2";
const MUTES: &str = "/api/social/profile/getmute";
const MUTE: &str = "/api/social/profile/setmute";
const LABELS: &str = "/api/convlabel/get";
const LABEL: &str = "/api/convlabel/update";

fn person(id: &str) -> ConversationId {
    ConversationId {
        kind: ConversationKind::Direct,
        remote_id: id.into(),
    }
}

fn group(id: &str) -> ConversationId {
    ConversationId {
        kind: ConversationKind::Group,
        remote_id: id.into(),
    }
}

fn labels() -> Value {
    let list = json!([
        {"id": 2, "text": "Gia đình", "color": "#00ff00", "offset": 1, "conversations": [], "later": "kept"},
        {"id": 1, "text": "Công việc", "color": "#ff0000", "offset": 0, "conversations": ["u7", "g9", "x1"]},
    ]);
    json!({"labelData": list.to_string(), "version": 5})
}

#[tokio::test]
async fn reads_how_things_are_arranged() {
    let (fake, session) = start().await;
    fake.answer(
        PINS,
        Answer::Data(json!({"conversations": ["g9", "u7", 3, ""], "version": 1})),
    );
    fake.answer(
        MUTES,
        Answer::Data(json!({
            "chatEntries": [{"id": "7", "duration": 3600, "startTime": 1000}, {"id": "8", "duration": -1, "startTime": 1000}, {}],
            "groupChatEntries": [{"id": 9, "duration": "-1"}],
        })),
    );
    fake.answer(LABELS, Answer::Data(labels()));
    let arrangement = fetch_arrangement(&client(), &session).await;
    assert_eq!(arrangement.pinned.unwrap(), [group("9"), person("7")]);
    assert_eq!(
        arrangement.muted.unwrap(),
        [
            (person("7"), 4_600_000),
            (person("8"), i64::MAX),
            (group("9"), i64::MAX)
        ]
    );
    let labels = arrangement.labels.unwrap();
    let names: Vec<_> = labels
        .iter()
        .map(|(label, _)| (label.id, &*label.name))
        .collect();
    assert_eq!(names, [(1, "Công việc"), (2, "Gia đình")]);
    assert_eq!(labels[0].1, [person("7"), group("9")]);
}

#[tokio::test]
async fn what_cannot_be_read_is_missing_and_not_empty() {
    let (fake, session) = start().await;
    fake.answer(PINS, Answer::Status(500));
    fake.answer(MUTES, Answer::Data(json!({"chatEntries": []})));
    fake.answer(LABELS, Answer::Data(json!({"labelData": "hỏng"})));
    let arrangement = fetch_arrangement(&client(), &session).await;
    assert_eq!(
        (arrangement.pinned, arrangement.muted, arrangement.labels),
        (None, Some(vec![]), None)
    );
}

#[tokio::test]
async fn pinning_and_silencing_say_what_the_server_expects() {
    let (fake, session) = start().await;
    fake.answer(PIN, Answer::Data(json!("")));
    fake.answer(PINS, Answer::Data(json!({"conversations": ["g9"]})));
    let pinned = set_pinned(&client(), &session, &group("9"), true)
        .await
        .unwrap();
    assert_eq!(pinned, [group("9")]);
    set_pinned(&client(), &session, &person("7"), false)
        .await
        .unwrap();
    assert_eq!(
        fake.bodies(PIN),
        [
            json!({"actionType": 1, "conversations": ["g9"]}),
            json!({"actionType": 2, "conversations": ["u7"]})
        ]
    );

    fake.answer(MUTE, Answer::Data(json!("")));
    fake.answer(MUTES, Answer::Data(json!({})));
    for (id, seconds) in [(person("7"), 3600), (group("9"), -1), (person("7"), 0)] {
        mute(&client(), &session, &id, seconds, 5_000)
            .await
            .unwrap();
    }
    let sent = |body: &Value| {
        ["toid", "duration", "action", "startTime", "muteType"].map(|name| body[name].clone())
    };
    let sent: Vec<_> = fake.bodies(MUTE).iter().map(sent).collect();
    assert_eq!(
        sent,
        [
            [json!("7"), json!(3600), json!(1), json!(5), json!(1)],
            [json!("9"), json!(-1), json!(1), json!(5), json!(2)],
            [json!("7"), json!(-1), json!(3), json!(5), json!(1)],
        ]
    );
}

#[tokio::test]
async fn a_label_moves_and_everything_else_goes_back_as_it_came() {
    let (fake, session) = start().await;
    fake.answer(LABELS, Answer::Data(labels()));
    fake.answer(LABEL, Answer::Data(json!({})));
    let labels = set_label(&client(), &session, &person("7"), Some(2))
        .await
        .unwrap();
    assert_eq!(
        (&labels[0].1, &labels[1].1),
        (&vec![group("9")], &vec![person("7")])
    );
    let sent = &fake.bodies(LABEL)[0];
    assert_eq!(sent["version"], 5);
    let list: Value = serde_json::from_str(sent["labelData"].as_str().unwrap()).unwrap();
    assert_eq!(
        (&list[0]["later"], &list[0]["conversations"]),
        (&json!("kept"), &json!(["u7"]))
    );
    assert_eq!(list[1]["conversations"], json!(["g9", "x1"]));

    set_label(&client(), &session, &person("7"), None)
        .await
        .unwrap();
    let unknown = set_label(&client(), &session, &person("7"), Some(4)).await;
    assert_eq!(unknown, Err(ErrorCode::NotFound));
    fake.answer(
        LABELS,
        Answer::Data(json!({"labelData": "hỏng", "version": 5})),
    );
    assert!(
        set_label(&client(), &session, &person("7"), Some(2))
            .await
            .is_err()
    );
    assert_eq!(
        fake.bodies(LABEL).len(),
        2,
        "a list that was not understood is never written"
    );
}
