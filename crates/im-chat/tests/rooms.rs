//! Calls in groups, as the official client reads and writes them.

mod common;

use std::time::Duration;

use common::{Answer, client, start};
use im_chat::{
    CallNews, CallResult, Called, Invitation, Partner, add_to_room, answer_room, ask_for_room,
    give_up_room, invite_to_room, leave_room, parse_calls, report_room, ring_in_room, tell_room,
};
use im_model::ErrorCode;
use serde_json::{Value, json};

const NOW: i64 = 1_766_700_000_000;
const ME: &str = "1000001";

fn news(act: &str, data: &Value) -> Option<CallNews> {
    let content = json!({"act_type": "voip", "act": act, "data": data.to_string()});
    parse_calls(&json!({"controls": [{"content": content}]}), ME, NOW).pop()
}

fn request(change: impl Fn(&mut Value)) -> Option<Invitation> {
    let mut data = json!({
        "id": 77, "fromId": 22, "receiverId": 11, "hostCall": 22, "ts": NOW - 2000, "interval": 5, "status": 0,
        "groupId": 900, "groupNoiseId": "5000001", "groupName": "Nhóm", "maxUsers": 5, "callType": 0,
        "callSetting": {"session": "bi-mat", "servers": [{"rtpaddr": "171.244.0.1:4200", "rtcpaddr": "171.244.0.1:4200"}]},
        "partnerInfo": [{"userId": 22, "audioState": 0, "videoState": 1, "callState": 7},
            {"userId": 33, "audioState": 1, "videoState": 1, "callState": 1}],
        "mapNoiseId": {"22": "1000000000000000002", "33": "1000000000000000003"},
    });
    change(&mut data);
    match news("group_request", &data)? {
        CallNews::Invited(invitation) => Some(*invitation),
        other => panic!("{other:?}"),
    }
}

fn partner(id: u32, person: Option<&str>, takes_part: bool, is_silent: bool) -> Partner {
    Partner {
        id,
        person: person.map(Into::into),
        takes_part: Some(takes_part),
        is_silent: Some(is_silent),
    }
}

#[test]
fn a_group_calls_us() {
    let invitation = request(|_| {}).expect("an invitation");
    assert_eq!(invitation.caller, "1000000000000000002");
    let meeting = &invitation.meeting;
    assert_eq!((meeting.call, meeting.us, meeting.them), (77, 11, 22));
    assert_eq!(
        (&*meeting.session, meeting.relays.len(), invitation.is_video),
        ("bi-mat", 1, false)
    );
    let room = invitation.room.expect("a room");
    assert_eq!((&*room.group, room.host), ("5000001", 22));
    assert_eq!(room.every, Duration::from_secs(5));
    assert_eq!(
        room.people,
        [
            partner(22, Some("1000000000000000002"), true, false),
            Partner {
                takes_part: None,
                ..partner(33, Some("1000000000000000003"), false, true)
            }
        ]
    );
}

#[test]
fn an_invitation_that_is_not_for_us_does_not_ring() {
    assert_eq!(request(|data| data["ts"] = json!(NOW - 90_000)), None);
    // From another device of ours, by either of our ids.
    assert_eq!(request(|data| data["fromId"] = json!(11)), None);
    assert_eq!(request(|data| data["mapNoiseId"]["22"] = json!(ME)), None);
    assert_eq!(request(|data| data["callSetting"] = json!({})), None);
    // One at home must not be talked to, so there is nothing to go to.
    let at_home = request(|data| {
        data["callSetting"]["servers"][0]["rtpaddr"] = json!("192.168.1.1:4200");
    });
    assert!(at_home.expect("an invitation").meeting.relays.is_empty());
}

#[test]
fn strange_fields_do_no_harm() {
    let every = |value: Value| {
        request(|data| data["interval"] = value.clone())
            .unwrap()
            .room
            .unwrap()
            .every
    };
    assert_eq!(every(json!(5000)), Duration::from_secs(5));
    assert_eq!(every(json!(-1)), Duration::from_secs(10));
    assert_eq!(every(json!(null)), Duration::from_secs(10));
    assert_eq!(every(json!(0)), Duration::from_secs(10));
    assert_eq!(every(json!(i64::MAX)), Duration::from_secs(60));
    // Nobody knows them, but the call is there.
    let unknown = request(|data| data["mapNoiseId"] = json!([1, 2])).unwrap();
    assert_eq!(unknown.caller, "");
}

#[test]
fn people_come_and_go() {
    let people = |act: &str, data: Value| match news(act, &data) {
        Some(CallNews::Partners { call: 77, people }) => people,
        other => panic!("{other:?}"),
    };
    let answered = people(
        "group_answer",
        json!({"id": 77, "fromId": 33, "hostCall": 22, "status": 0, "audioState": 1}),
    );
    assert_eq!(answered, [partner(33, None, true, true)]);
    let declined = people(
        "group_answer",
        json!({"id": 77, "fromId": 33, "status": 3, "audioState": 0}),
    );
    assert_eq!(declined, [partner(33, None, false, false)]);
    assert_eq!(
        news(
            "group_answer",
            &json!({"id": 77, "fromId": 33, "status": 5})
        ),
        None
    );
    let gone = people("group_end_call", json!({"id": 77, "fromId": 33}));
    assert_eq!(gone[0].takes_part, Some(false));
    let params =
        json!({"callId": 77, "partnerInfo": [{"userId": 44, "audioState": 0, "callState": 7}]});
    let told = people("group_notify", json!({"params": params.to_string()}));
    assert_eq!(told, [partner(44, None, true, false)]);
    let added = people(
        "group_add_user",
        json!({"id": 77, "fromId": 22, "mapNoiseId": {"55": "1000000000000000005"}}),
    );
    assert_eq!(
        added,
        [Partner {
            id: 55,
            person: Some("1000000000000000005".into()),
            ..Partner::default()
        }]
    );
    assert_eq!(
        news("group_cancel", &json!({"id": 77, "fromId": 22})),
        Some(CallNews::Over(77))
    );
    assert_eq!(
        news("group_ring_ring", &json!({"id": 77, "fromId": 33})),
        Some(CallNews::Rings(77))
    );
}

#[tokio::test]
async fn we_tell_that_we_are_there() {
    let (fake, session) = start().await;
    for name in ["ringring", "answer", "ping", "broadcast", "endcall"] {
        let path = format!("/api/voicecall/group/{name}");
        fake.answer(&path, Answer::Data(json!({})));
    }
    let invitation = request(|_| {}).unwrap();
    let (http, meeting) = (client(), &invitation.meeting);
    let room = invitation.room.as_ref().unwrap();
    ring_in_room(&http, &session, 77, room).await.unwrap();
    answer_room(&http, &session, 77, room, true).await.unwrap();
    answer_room(&http, &session, 77, room, false).await.unwrap();
    tell_room(&http, &session, meeting, room, false, false, false)
        .await
        .unwrap();
    tell_room(&http, &session, meeting, room, true, true, true)
        .await
        .unwrap();
    leave_room(&http, &session, 77, room, 12).await.unwrap();

    let bodies = |name: &str| fake.bodies(&format!("/api/voicecall/group/{name}"));
    let inner = |body: &Value| -> Value {
        assert_eq!(
            (&body["callId"], &body["hostCall"]),
            (&json!(77), &json!(22))
        );
        serde_json::from_str(body["data"].as_str().unwrap()).unwrap()
    };
    assert_eq!(inner(&bodies("ringring")[0])["status"], 0);
    let answers = bodies("answer");
    assert_eq!(
        inner(&answers[0]),
        json!({"extendData": "", "codec": "", "status": 0, "callType": 0, "groupId": 900})
    );
    assert_eq!(inner(&answers[1])["status"], 3);
    assert_eq!(inner(&bodies("endcall")[0])["duration"], 12);
    let there = json!({"callId": 77, "hostCall": 22, "userId": 11, "callstate": 7, "audiostate": 0, "videostate": 1});
    let known = |body: &Value| {
        there
            .as_object()
            .unwrap()
            .keys()
            .map(|key| (key.clone(), body[key].clone()))
            .collect::<serde_json::Map<_, _>>()
    };
    assert_eq!(Value::from(known(&bodies("ping")[0])), there);
    let told = &bodies("broadcast")[0];
    assert_eq!(
        (&told["audiostate"], &told["videostate"]),
        (&json!(1), &json!(0))
    );
}

#[tokio::test]
async fn we_call_a_group() {
    let (fake, session) = start().await;
    let path = |name: &str| format!("/api/voicecall/group/{name}");
    for name in ["request", "cancel", "finish"] {
        fake.answer(&path(name), Answer::Data(json!({})));
    }
    let answer = json!({"status": 0, "callId": 78, "groupId": 900, "hostCall": 11,
        "callSetting": {"session": "bi-mat", "servers": [{"rtpaddr": "171.244.0.1:4200", "rtcpaddr": "171.244.0.1:4200"}]},
        "noise": {"22": "1000000000000000002"}});
    fake.answer(&path("requestcall"), Answer::Data(answer));
    let people = ["1000000000000000002".to_owned()];
    let called = Called {
        group: "5000001",
        name: "Nhóm",
        avatar: "",
        people: &people,
        is_video: true,
    };
    let http = client();
    let (meeting, room) = ask_for_room(&http, &session, called, 5).await.unwrap();
    assert_eq!((meeting.call, meeting.us, room.host), (78, 11, 11));
    assert_eq!(
        room.people[0].person.as_deref(),
        Some("1000000000000000002")
    );
    let relay = meeting.relays[0];
    invite_to_room(&http, &session, called, &meeting, &room, relay)
        .await
        .unwrap();
    let answer = json!({"status": 0, "params": {"noise": {"44": "1000000000000000004"}}});
    fake.answer(&path("adduser"), Answer::Data(answer));
    let more = ["1000000000000000004".to_owned()];
    let added = add_to_room(&http, &session, &meeting, &room, relay, &more).await;
    assert_eq!(added.unwrap()[0].id, 44);
    give_up_room(&http, &session, 78, &room).await.unwrap();
    let result = CallResult::Talked(12);
    report_room(&http, &session, 78, &room, &people, result, 99)
        .await
        .unwrap();

    let sent = |name: &str| fake.bodies(&path(name)).remove(0);
    let inner = |value: &Value| -> Value { serde_json::from_str(value.as_str().unwrap()).unwrap() };
    let asked = sent("requestcall");
    assert_eq!(
        (&asked["groupId"], &asked["typeRequest"]),
        (&json!("5000001"), &json!(1))
    );
    assert_eq!(inner(&asked["partners"]), json!(people));
    assert_eq!(inner(&asked["data"])["groupName"], "Nhóm");
    let rung = sent("request");
    assert_eq!(
        (&rung["callId"], &rung["session"]),
        (&json!(78), &json!("bi-mat"))
    );
    let data = inner(&rung["data"]);
    assert_eq!(
        (&data["hostCall"], &data["noiseId"]["22"]),
        (&json!(11), &json!("1000000000000000002"))
    );
    assert_eq!(inner(&data["data"])["rtpAddress"], "171.244.0.1:4200");
    let added = sent("adduser");
    assert_eq!(
        (&added["hostCall"], &added["session"]),
        (&json!(11), &json!("bi-mat"))
    );
    assert_eq!(inner(&added["partners"]), json!(more));
    assert_eq!(inner(&added["data"])["groupName"], "Nhóm");
    assert_eq!(sent("cancel")["hostCall"], 11);
    let told = sent("finish");
    assert_eq!(
        (&told["status"], &told["duration"], &told["joinTime"]),
        (&json!(50), &json!(12), &json!(99))
    );

    // Whoever may not do it is told so, and an answer without what is needed is no call.
    fake.answer(&path("requestcall"), Answer::Data(json!({"status": 4})));
    let refused = ask_for_room(&http, &session, called, 5).await;
    assert_eq!(refused.unwrap_err(), ErrorCode::Rejected);
    fake.answer(
        &path("requestcall"),
        Answer::Data(json!({"status": 0, "callId": 78})),
    );
    let empty = ask_for_room(&http, &session, called, 5).await;
    assert_eq!(empty.unwrap_err(), ErrorCode::Internal);
}
