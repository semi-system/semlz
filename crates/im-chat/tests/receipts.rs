mod common;

use common::{Answer, client, start};
use im_chat::{
    Outgoing, parse_messages, parse_receipts, parse_typing, send, tell_seen, tell_typing,
};
use im_model::{
    Content, ConversationId, ConversationKind, Mention, MessageKind, MessageRow, MessageState,
};
use im_store::Progress;
use serde_json::{Value, json};

const ME: &str = "1000001";

fn to(kind: ConversationKind) -> ConversationId {
    ConversationId {
        kind,
        remote_id: "7".into(),
    }
}

#[test]
fn reads_who_got_how_far() {
    let data = json!({
        "delivereds": [{"idTo": "1000002", "ts": "111"}, "{\"uidFrom\":\"1000003\",\"realMsgId\":\"5\",\"msgId\":\"0\"}", {"idTo": "1000004"}],
        "seens": [{"uidFrom": "1000002", "idTo": ME, "msgId": 6, "ts": 5}, "hỏng"],
        "clearUnreads": [{"idTo": "1000002", "lastMsgId": "9"}, {"groupId": "2000001", "lastMsgId": 8}],
    });
    let short = |sub| -> Vec<_> {
        let read = parse_receipts(502, sub, &data, ME);
        read.into_iter()
            .map(|r| {
                (
                    r.conversation.remote_id,
                    r.progress,
                    r.server_id.unwrap_or_default(),
                    r.ts_ms,
                )
            })
            .collect()
    };
    let entry = |who: &str, progress, id: &str, ts| (who.to_owned(), progress, id.to_owned(), ts);
    use Progress::*;
    let mut expected = vec![
        entry("1000002", Delivered, "", Some(111)),
        entry("1000003", Delivered, "5", None),
        entry("1000002", Seen, "6", Some(5)),
        entry("1000002", ReadByUs, "9", None),
        entry("2000001", ReadByUs, "8", None),
    ];
    assert_eq!(short(1), expected);
    expected[0].1 = Seen;
    expected[1].1 = Seen;
    assert_eq!(short(2), expected);
}

#[test]
fn reads_receipts_that_list_their_people() {
    let entry = |delivered: Value, seen: Value, id: &str| json!({"msgId": "0", "realMsgId": id, "deliveredUids": delivered, "seenUids": seen, "seen": 0, "mSTs": 5});
    let mut flagged = entry(json!(["1000004"]), json!([]), "4");
    flagged["seen"] = json!(1);
    let mut group = entry(json!(["1000002"]), json!([]), "5");
    group["groupId"] = json!("2000001");
    let data = json!({
        "delivereds": [
            entry(json!(["1000002"]), json!([]), "1"),
            entry(json!([1000003]), json!(["1000003"]), "2"),
            entry(json!([ME]), json!([]), "3"),
            flagged,
            group,
        ],
        "seens": [{"idTo": "1000002", "msgId": "6", "realMsgId": "0"}],
    });
    let read = parse_receipts(502, 0, &data, ME);
    let short: Vec<_> = read
        .iter()
        .map(|r| {
            let id = r.server_id.as_deref().unwrap_or_default();
            (&*r.conversation.remote_id, r.progress, id)
        })
        .collect();
    use Progress::*;
    assert_eq!(
        short,
        [
            ("1000002", Delivered, "1"),
            ("1000003", Seen, "2"),
            ("1000004", Seen, "4"),
            ("1000002", Seen, "6"),
            ("2000001", Delivered, "5"),
        ]
    );
}

#[test]
fn reads_who_has_seen_what_in_groups() {
    let data = json!({"groupSeens": [
        {"groupId": "9", "msgId": "6", "seenUids": [ME, "1000002", 1000003]},
        {"groupId": "9", "msgId": "7", "seenUids": [ME]}, {"msgId": "8", "seenUids": ["1000002"]}]});
    let read = parse_receipts(522, 0, &data, ME);
    assert_eq!(read.len(), 1, "{read:?}");
    assert_eq!(read[0].conversation.kind, ConversationKind::Group);
    assert_eq!(read[0].server_id.as_deref(), Some("6"));
    assert_eq!(read[0].people, ["1000002", "1000003"]);
}

#[test]
fn reads_who_is_writing() {
    let data = json!({"actions": [
        {"act_type": "typing", "data": "{\"uid\":\"1000002\",\"ts\":\"1\"}"},
        {"act_type": "typing", "data": {"uid": 1000003, "gid": "2000001"}},
        {"act_type": "typing", "data": "\"uid\":\"1000004\", \"ts\": \"1700000000001\", \"isPC\":0"}, {"act_type": "typing", "data": "\"uid"},
        {"act_type": "typing", "data": {"uid": ME}}, {"act_type": "online_status", "data": "{\"uid\":\"5\"}"}]});
    let read = parse_typing(&data, ME);
    let short: Vec<_> = read
        .iter()
        .map(|(place, who)| (place.kind, &*place.remote_id, &**who))
        .collect();
    use ConversationKind::*;
    assert_eq!(
        short,
        [
            (Direct, "1000002", "1000002"),
            (Group, "2000001", "1000003"),
            (Direct, "1000004", "1000004"), // As the service really sends it: without braces.
        ]
    );
}

#[tokio::test]
async fn telling_names_the_latest_message() {
    let (fake, session) = start().await;
    let paths = [
        "/api/message/seenv2",
        "/api/group/seenv2",
        "/api/message/typing",
        "/api/group/typing",
    ];
    for path in paths {
        fake.answer(path, Answer::Data(json!({})));
    }
    let latest = MessageRow {
        local_id: 1,
        server_id: Some("6001".into()),
        client_id: Some(6000),
        sender_id: "1000003".into(),
        sender_name: String::new(),
        sender_avatar: String::new(),
        body: String::new(),
        kind: MessageKind::Photo,
        attachment: None,
        quote: None,
        reactions: vec![],
        ts_ms: 5,
        outgoing: false,
        state: MessageState::Sent,
        recalled: false,
        removed: false,
        reached: Default::default(),
        expires_ms: 0,
        seen_by: vec![],
        mentions: vec![],
        styles: vec![],
    };
    for (kind, path, field, target) in [
        (ConversationKind::Direct, paths[0], "senderId", "0"),
        (ConversationKind::Group, paths[1], "grid", "7"),
    ] {
        tell_seen(&client(), &session, &to(kind), &latest)
            .await
            .unwrap();
        tell_typing(&client(), &session, &to(kind)).await.unwrap();
        let infos: Value =
            serde_json::from_str(fake.bodies(path)[0]["msgInfos"].as_str().unwrap()).unwrap();
        assert_eq!(infos[field], "7");
        assert_eq!(
            infos["data"],
            json!([{"cmi": "6000", "gmi": "6001", "si": "1000003", "di": target, "mt": "chat.photo", "st": 0, "at": 0, "cmd": 0, "ts": 5}])
        );
    }
    assert_eq!(
        fake.bodies(paths[2]),
        [json!({"toid": "7", "destType": 3, "imei": "device-0001"})]
    );
    assert_eq!(
        fake.bodies(paths[3]),
        [json!({"grid": "7", "imei": "device-0001"})]
    );
}

#[tokio::test]
async fn names_in_a_group_call_people() {
    let (fake, session) = start().await;
    fake.answer("/api/group/mention", Answer::Data(json!({"msgId": "1"})));
    fake.answer("/api/message/sms", Answer::Data(json!({"msgId": "1"})));
    let mentions = vec![
        Mention {
            user_id: String::new(),
            start: 0,
            length: 4,
        },
        Mention {
            user_id: "1000002".into(),
            start: 5,
            length: 5,
        },
    ];
    let content = Content {
        body: "@All @Ánh 👋".into(),
        mentions: mentions.clone(),
        ..Content::default()
    };
    for kind in [ConversationKind::Group, ConversationKind::Direct] {
        let message = Outgoing {
            to: &to(kind),
            client_id: 9,
            content: &content,
            quoted: None,
            upload: None,
            lifetime_ms: 0,
        };
        send(&client(), &session, &message).await;
    }
    let body = &fake.bodies("/api/group/mention")[0];
    let info: Value = serde_json::from_str(body["mentionInfo"].as_str().unwrap()).unwrap();
    assert_eq!(
        info,
        json!([{"pos": 0, "uid": "-1", "len": 4, "type": 1}, {"pos": 5, "uid": "1000002", "len": 5, "type": 0}])
    );
    assert!(
        fake.bodies("/api/message/sms")[0]
            .get("mentionInfo")
            .is_none()
    );

    let entry = json!({"msgId": "1", "uidFrom": "1000002", "idTo": "7", "ts": 1, "msgType": "webchat", "content": {"title": "x"}, "mentions": info});
    let read = parse_messages(&json!({"groupMsgs": [entry]}), ME, true).remove(0);
    assert_eq!(read.mentions, mentions);
}
