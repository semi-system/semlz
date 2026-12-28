mod common;

use common::{Answer, client, start};
use im_chat::{pin, pin_item, pin_order, pins, unpin};
use im_model::{ConversationId, ConversationKind, ErrorCode, MessageKind, PinKind, Quote};
use serde_json::{Value, json};

fn place(kind: ConversationKind) -> ConversationId {
    ConversationId {
        kind,
        remote_id: "9".into(),
    }
}

fn a_pin(id: &str, kind: i64, message: &str) -> Value {
    let about = json!({"client_msg_id": "17", "global_msg_id": message, "msg_type": 32,
        "senderName": "Ánh", "senderUid": "1000002", "title": " Ảnh "});
    json!({"id": id, "type": kind, "creatorId": "1000003", "createTime": 1_700_000_000_736_i64, "params": about.to_string()})
}

#[tokio::test]
async fn pins_of_groups_and_of_two_people_are_read() {
    let (fake, session) = start().await;
    // What was pinned can lack its message, and links are not known.
    let list = json!([a_pin("70", 2, "5"), a_pin("71", 1, "6"), a_pin("72", 2, "")]);
    for (kind, path, answer) in [
        (
            ConversationKind::Group,
            "/api/board/pin/list",
            json!({"boardVersion": 8, "groupId": "9", "pinLimit": 3, "items": list}),
        ),
        (
            ConversationKind::Direct,
            "/api/friendboard/list",
            json!({"version": 8, "data": list}),
        ),
    ] {
        fake.answer(path, Answer::Data(answer));
        let known = pins(&client(), &session, &place(kind)).await.unwrap();
        assert_eq!(known.len(), 1, "{known:?}");
        assert_eq!((&*known[0].id, &*known[0].creator), ("70", "1000003"));
        assert_eq!(known[0].created_ms, 1_700_000_000_736);
        let message = Quote {
            kind: MessageKind::Photo,
            server_id: "5".into(),
            client_id: "17".into(),
            sender_id: "1000002".into(),
            sender_name: "Ánh".into(),
            text: "Ảnh".into(),
        };
        assert_eq!(known[0].message, message);
    }
    // How a group says that it has never had any.
    fake.answer("/api/board/pin/list", Answer::Error(265));
    let none = pins(&client(), &session, &place(ConversationKind::Group)).await;
    assert_eq!(none, Ok(vec![]));
}

#[tokio::test]
async fn notes_and_polls_are_pinned_as_well() {
    let (fake, session) = start().await;
    let group = place(ConversationKind::Group);
    let list = json!({"boardVersion": 8, "items": [
        a_pin("70", 2, "5"),
        {"id": "71", "type": 0, "creatorId": "1000003", "params": "{\"title\":\"Mang áo ấm\"}"},
        {"id": "72", "type": 3, "creatorId": "1000003", "params": "{\"pollId\":72,\"title\":\"Đi đâu?\"}"},
    ]});
    fake.answer("/api/board/pin/list", Answer::Data(list));
    let known = pins(&client(), &session, &group).await.unwrap();
    let known: Vec<_> = known
        .iter()
        .map(|pin| (pin.kind, &*pin.message.text))
        .collect();
    assert_eq!(
        known,
        [
            (PinKind::Message, "Ảnh"),
            (PinKind::Note, "Mang áo ấm"),
            (PinKind::Poll, "Đi đâu?"),
        ]
    );
    for path in [
        "/api/board/pinv2",
        "/api/board/pin/update",
        "/api/board/unpinv2",
    ] {
        fake.answer(path, Answer::Data(json!("")));
    }
    let http = client();
    pin_item(&http, &session, "9", PinKind::Poll, "72")
        .await
        .unwrap();
    assert_eq!(
        fake.bodies("/api/board/pinv2"),
        [json!({"grid": "9", "topicId": "72", "type": 3})]
    );
    pin_order(&http, &session, &group, "72").await.unwrap();
    let topic = |id: &str, kind: i64| json!({"topicId": id, "topicType": kind});
    assert_eq!(
        fake.bodies("/api/board/pin/update"),
        [json!({"groupId": "9", "boardVersion": 8,
            "topics": [topic("72", 3), topic("70", 2), topic("71", 0)]})]
    );
    let gone = pin_order(&http, &session, &group, "99").await;
    assert_eq!(gone, Err(ErrorCode::NotFound));
    unpin(&http, &session, &group, "71").await.unwrap();
    assert_eq!(
        fake.bodies("/api/board/unpinv2"),
        [json!({"grid": "9", "topic": topic("71", 0), "boardVersion": 8, "imei": "device-0001"})]
    );
}

#[tokio::test]
async fn a_message_is_pinned_and_released() {
    let (fake, session) = start().await;
    let message = Quote {
        kind: MessageKind::Text,
        server_id: "5".into(),
        client_id: "17".into(),
        sender_id: "1000002".into(),
        sender_name: "Ánh".into(),
        text: "x".repeat(300),
    };
    let about = json!({"client_msg_id": "17", "global_msg_id": "5", "msg_type": 1,
        "senderName": "Ánh", "senderUid": "1000002", "title": "x".repeat(200)});
    let topic = json!({"type": 2, "color": -16_777_216, "emoji": "", "startTime": -1, "duration": -1,
        "repeat": 0, "pinAct": 1, "params": about.to_string()});
    let with = |mut body: Value, more: Value| {
        let more = more.as_object().unwrap().clone();
        body.as_object_mut().unwrap().extend(more);
        body
    };
    let topics = json!([{"topicId": "70", "topicType": 2}]);

    let group = place(ConversationKind::Group);
    let make = "/api/board/topic/createv2";
    fake.answer(make, Answer::Data(json!({"id": "70"})));
    pin(&client(), &session, &group, &message).await.unwrap();
    let sent = with(
        topic.clone(),
        json!({"grid": "9", "src": 1, "imei": "device-0001"}),
    );
    assert_eq!(fake.bodies(make), [sent]);
    // The list has to be the one that the server has now.
    let list = json!({"boardVersion": 8, "items": []});
    fake.answer("/api/board/pin/list", Answer::Data(list));
    fake.answer("/api/board/multi_unpin", Answer::Data(json!("")));
    unpin(&client(), &session, &group, "70").await.unwrap();
    assert_eq!(
        fake.bodies("/api/board/multi_unpin"),
        [json!({"grid": "9", "topics": topics, "boardVersion": 8, "imei": "device-0001"})]
    );

    let friend = place(ConversationKind::Direct);
    let list = json!({"version": 7, "data": []});
    fake.answer("/api/friendboard/list", Answer::Data(list));
    let make = "/api/friendboard/create";
    fake.answer(make, Answer::Data(json!({"data": {}, "version": 8})));
    pin(&client(), &session, &friend, &message).await.unwrap();
    let topic = with(topic, json!({"src": -1}));
    let place = json!({"conversationId": "9", "version": 7, "lang": "vi", "imei": "device-0001"});
    assert_eq!(
        fake.bodies(make),
        [with(place.clone(), json!({"topic": topic}))]
    );
    let release = "/api/friendboard/multi_unpin";
    fake.answer(release, Answer::Data(json!({"version": 9})));
    unpin(&client(), &session, &friend, "70").await.unwrap();
    assert_eq!(
        fake.bodies(release),
        [with(place, json!({"topics": topics}))]
    );
    fake.answer(make, Answer::Error(1));
    let refused = pin(&client(), &session, &friend, &message).await;
    assert_eq!(refused, Err(ErrorCode::Rejected));
}
