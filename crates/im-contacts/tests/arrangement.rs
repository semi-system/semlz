mod common;

use common::{Answer, client, start};
use im_contacts::{
    fetch_arrangement, mute, pin_as_kept, set_aside, set_hidden, set_hidden_pin, set_label,
    set_lifetime, set_pinned, set_two_boxes,
};
use im_model::{ConversationId, ConversationKind, ErrorCode, Hidden};
use serde_json::{Value, json};

const PINS: &str = "/api/pinconvers/list";
const PIN: &str = "/api/pinconvers/updatev2";
const MUTES: &str = "/api/social/profile/getmute";
const MUTE: &str = "/api/social/profile/setmute";
const LABELS: &str = "/api/convlabel/get";
const LABEL: &str = "/api/convlabel/update";
const HIDDEN: &str = "/api/hiddenconvers/get-all";
const HIDE: &str = "/api/hiddenconvers/add-remove";
const PIN_CODE: &str = "/api/hiddenconvers/update-pin";
const LIFETIMES: &str = "/api/conv/autodelete/getConvers";
const LIVE: &str = "/api/conv/autodelete/updateConvers";
const ASIDE: &str = "/api/archivedchat/list";
const PUT_ASIDE: &str = "/api/archivedchat/update";
const SETTINGS: &str = "/api/setting/me";
const SET: &str = "/api/setting/update";
const DAY_MS: i64 = 24 * 3600 * 1000;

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

#[tokio::test]
async fn hidden_conversations_and_their_digits_are_read() {
    let (fake, session) = start().await;
    fake.answer(
        HIDDEN,
        Answer::Data(json!({"pin": "ab12", "threads": [
            {"thread_id": "7", "is_group": 0}, {"thread_id": "9", "is_group": 1}, {"is_group": 1}]})),
    );
    let hidden = fetch_arrangement(&client(), &session).await.hidden;
    let expected = Hidden {
        pin: "ab12".into(),
        conversations: vec![person("7"), group("9")],
    };
    assert_eq!(hidden, Some(expected));
    // As it is before the first digits are chosen.
    fake.answer(HIDDEN, Answer::Data(json!({"pin": null, "threads": []})));
    let hidden = fetch_arrangement(&client(), &session).await.hidden;
    assert_eq!(hidden, Some(Hidden::default()));
    // An answer in another form is no reason to show everything.
    fake.answer(HIDDEN, Answer::Data(json!({"pin": "ab12"})));
    let hidden = fetch_arrangement(&client(), &session).await.hidden;
    assert_eq!(hidden, None);
}

#[tokio::test]
async fn hiding_and_showing_again_say_what_the_server_expects() {
    let (fake, session) = start().await;
    fake.answer(HIDE, Answer::Data(json!("")));
    fake.answer(
        HIDDEN,
        Answer::Data(json!({"pin": "ab12", "threads": [{"thread_id": "9", "is_group": 1}]})),
    );
    let hidden = set_hidden(&client(), &session, &group("9"), true)
        .await
        .unwrap();
    assert_eq!(hidden.conversations, [group("9")]);
    set_hidden(&client(), &session, &person("7"), false)
        .await
        .unwrap();
    let device = &session.identity.device_id;
    assert_eq!(
        fake.bodies(HIDE),
        [
            json!({"add_threads": r#"[{"is_group":1,"thread_id":"9"}]"#, "del_threads": "[]", "imei": device}),
            json!({"add_threads": "[]", "del_threads": r#"[{"is_group":0,"thread_id":"7"}]"#, "imei": device}),
        ]
    );
}

#[tokio::test]
async fn only_four_digits_open_what_is_hidden() {
    let (fake, session) = start().await;
    fake.answer(PIN_CODE, Answer::Data(json!("")));
    let kept = "81dc9bdb52d04dc20036dbd8313ed055";
    fake.answer(HIDDEN, Answer::Data(json!({"pin": kept, "threads": []})));
    let hidden = set_hidden_pin(&client(), &session, "1234").await.unwrap();
    assert_eq!(pin_as_kept("1234"), Some(hidden.pin));
    for wrong in ["", "123", "12345", "12a4", "١٢٣٤"] {
        assert_eq!(pin_as_kept(wrong), None, "{wrong}");
        let refused = set_hidden_pin(&client(), &session, wrong).await;
        assert_eq!(refused, Err(ErrorCode::Rejected), "{wrong}");
    }
    let sent = fake.bodies(PIN_CODE);
    assert_eq!((sent.len(), &sent[0]["new_pin"]), (1, &json!(kept)));
}

#[tokio::test]
async fn lifetimes_are_read_and_set() {
    let (fake, session) = start().await;
    fake.answer(LIVE, Answer::Data(json!("")));
    fake.answer(
        LIFETIMES,
        Answer::Data(json!({"convers": [
            {"destId": "7", "isGroup": false, "ttl": DAY_MS, "createdAt": 1},
            {"destId": 9, "isGroup": true, "ttl": 7 * DAY_MS, "createdAt": 1},
            {"destId": "8", "isGroup": false, "ttl": 0, "createdAt": 1}, {}]})),
    );
    let expected = [(person("7"), DAY_MS), (group("9"), 7 * DAY_MS)];
    let read = fetch_arrangement(&client(), &session).await.lifetimes;
    assert_eq!(read.unwrap(), expected);
    let after = set_lifetime(&client(), &session, &group("9"), 7 * DAY_MS)
        .await
        .unwrap();
    assert_eq!(after, expected);
    assert_eq!(
        fake.bodies(LIVE),
        [json!({"threadId": "9", "isGroup": 1, "ttl": 7 * DAY_MS, "clientLang": "vi"})]
    );
}

#[tokio::test]
async fn those_aside_are_known_and_changed() {
    let (fake, session) = start().await;
    let items =
        json!({"items": [{"id": "7", "type": 0}, {"id": "9", "type": 1}, {}], "version": 1});
    fake.answer(ASIDE, Answer::Data(items));
    fake.answer(SETTINGS, Answer::Data(json!({"archived_chat_status": 1})));
    let aside = fetch_arrangement(&client(), &session).await.aside.unwrap();
    assert!(aside.on);
    assert_eq!(aside.conversations, [person("7"), group("9")]);

    fake.answer(PUT_ASIDE, Answer::Data(json!({"needResync": false})));
    for (is_aside, act) in [(true, 0), (false, 1)] {
        set_aside(&client(), &session, &group("9"), is_aside, 5)
            .await
            .unwrap();
        let sent = fake.bodies(PUT_ASIDE).pop().unwrap();
        assert_eq!(sent["actionType"], act);
        assert_eq!(sent["ids"], json!([{"id": "9", "type": 1}]));
        assert_eq!(sent["version"], 5);
    }
    fake.answer(SET, Answer::Data(json!("")));
    set_two_boxes(&client(), &session, false).await.unwrap();
    assert_eq!(
        fake.bodies(SET).pop().unwrap(),
        json!({"archivedChatStatus": 0})
    );
}

#[tokio::test]
async fn boxes_stay_as_they_are_if_one_answer_is_missing() {
    let (fake, session) = start().await;
    fake.answer(ASIDE, Answer::Data(json!({"items": []})));
    fake.answer(SETTINGS, Answer::Status(500));
    assert_eq!(fetch_arrangement(&client(), &session).await.aside, None);
}
