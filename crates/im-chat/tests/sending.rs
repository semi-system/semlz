mod common;

use std::collections::HashSet;
use std::sync::Arc;

use common::{Answer, client, session, start};
use im_chat::{
    ClientIds, Outgoing, Recalled, SendOutcome, hide, parse_reactions, preload, recall, recall_all,
    send, send_reaction,
};
use im_model::{
    Attachment, Content, ConversationId, ConversationKind, ErrorCode, MessageKind, MessageRow,
    MessageState, Quote, StickerId, Upload,
};
use im_transport::{AuthorizedSession, HttpClient};
use serde_json::{Value, json};
use url::Url;

const DIRECT: &str = "/api/message/sms";
const GROUP: &str = "/api/group/sendmsg";

fn to(kind: ConversationKind) -> ConversationId {
    ConversationId {
        kind,
        remote_id: "7".into(),
    }
}

fn text(body: &str) -> Content {
    Content {
        body: body.into(),
        ..Content::default()
    }
}

async fn send_text(
    http: &HttpClient,
    session: &AuthorizedSession,
    to: &ConversationId,
    client_id: u64,
    body: &str,
) -> SendOutcome {
    let content = &text(body);
    let message = Outgoing {
        to,
        client_id,
        content,
        quoted: None,
        upload: None,
        lifetime_ms: 0,
    };
    send(http, session, &message).await
}

#[tokio::test]
async fn direct_and_group_use_their_own_endpoint_and_fields() {
    let (fake, session) = start().await;
    fake.answer(DIRECT, Answer::Data(json!({"msgId": "5001"})));
    fake.answer(GROUP, Answer::Data(json!({"msgId": 5002})));

    let one = send_text(
        &client(),
        &session,
        &to(ConversationKind::Direct),
        99,
        "Chào\nbạn",
    )
    .await;
    let two = send_text(
        &client(),
        &session,
        &to(ConversationKind::Group),
        100,
        "Chào",
    )
    .await;

    assert_eq!(
        one,
        SendOutcome::Accepted {
            server_id: Some("5001".into())
        }
    );
    assert_eq!(
        two,
        SendOutcome::Accepted {
            server_id: Some("5002".into())
        }
    );
    assert_eq!(
        fake.bodies(DIRECT),
        [
            json!({"toid": "7", "message": "Chào\nbạn", "clientId": 99, "imei": "device-0001", "ttl": 0})
        ]
    );
    assert_eq!(
        fake.bodies(GROUP),
        [
            json!({"grid": "7", "message": "Chào", "clientId": 100, "imei": "device-0001", "visibility": 0})
        ]
    );
}

#[tokio::test]
async fn outcomes_say_what_is_known() {
    let (fake, session) = start().await;
    for (answer, wanted) in [
        (
            Answer::Data(json!({})),
            SendOutcome::Accepted { server_id: None },
        ),
        (
            Answer::Data(json!({"msgId": "0"})),
            SendOutcome::Accepted { server_id: None },
        ),
        (Answer::Error(1), SendOutcome::Rejected(ErrorCode::Rejected)),
        (
            Answer::Error(600),
            SendOutcome::Rejected(ErrorCode::SessionExpired),
        ),
        (
            Answer::Status(429),
            SendOutcome::Rejected(ErrorCode::RateLimited),
        ),
        // The request arrived; whether it was carried out is unknown.
        (Answer::Never, SendOutcome::Uncertain),
        (Answer::Status(502), SendOutcome::Uncertain),
    ] {
        fake.answer(DIRECT, answer);
        let outcome = send_text(&client(), &session, &to(ConversationKind::Direct), 1, "x").await;
        assert_eq!(outcome, wanted);
    }
    assert_eq!(fake.bodies(DIRECT).len(), 7, "nothing was sent twice");
}

#[tokio::test]
async fn an_unreachable_server_means_not_sent() {
    let nowhere = session(&Url::parse("http://127.0.0.1:1").unwrap());
    let outcome = send_text(&client(), &nowhere, &to(ConversationKind::Direct), 1, "x").await;
    assert_eq!(outcome, SendOutcome::Rejected(ErrorCode::Network));
}

#[tokio::test]
async fn blank_text_is_not_sent() {
    let (fake, session) = start().await;
    for text in ["", "  \n\t "] {
        let outcome = send_text(&client(), &session, &to(ConversationKind::Direct), 1, text).await;
        assert_eq!(outcome, SendOutcome::Rejected(ErrorCode::Rejected));
    }
    assert!(fake.seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn history_is_not_live() {
    let (fake, session) = start().await;
    let messages: Value = serde_json::from_str(include_str!(
        "../../../docs/protocol/fixtures/messages.json"
    ))
    .unwrap();
    fake.answer("/api/preloadconvers/get-last-msgs", Answer::Data(messages));

    let latest = preload(&client(), &session).await.unwrap();
    assert_eq!(latest.len(), 7);
    assert!(latest.iter().all(|m| !m.live));
    assert_eq!(
        fake.bodies("/api/preloadconvers/get-last-msgs")[0]["threadIdLocalMsgId"],
        "{}"
    );

    fake.answer("/api/preloadconvers/get-last-msgs", Answer::Error(600));
    let error = preload(&client(), &session).await.unwrap_err();
    assert_eq!(error, ErrorCode::SessionExpired);
}

#[test]
fn client_ids_strictly_increase() {
    let ids = Arc::new(ClientIds::default());
    let threads: Vec<_> = (0..4)
        .map(|_| {
            let ids = ids.clone();
            std::thread::spawn(move || (0..10_000).map(|_| ids.next()).collect::<Vec<_>>())
        })
        .collect();
    let mut all = HashSet::new();
    for thread in threads {
        let ids = thread.join().unwrap();
        assert!(ids.is_sorted_by(|a, b| a < b));
        all.extend(ids);
    }
    assert_eq!(all.len(), 40_000);
    assert!(
        all.iter().all(|id| *id > 1_700_000_000_000),
        "they look like the current time"
    );
}

fn original() -> MessageRow {
    MessageRow {
        local_id: 1,
        server_id: Some("6001".into()),
        client_id: Some(6000),
        sender_id: "1000002".into(),
        sender_name: "Ánh".into(),
        sender_avatar: String::new(),
        body: "Biển".into(),
        kind: MessageKind::Photo,
        attachment: Some(Attachment {
            url: "https://p.zdn.vn/a.jpg".into(),
            thumb: "https://p.zdn.vn/t.jpg".into(),
            width: 12,
            height: 8,
            ..Attachment::default()
        }),
        quote: None,
        mentions: vec![],
        styles: vec![],
        reactions: vec![],
        ts_ms: 1_766_700_000_001,
        outgoing: false,
        state: MessageState::Sent,
        recalled: false,
        removed: false,
        reached: Default::default(),
        expires_ms: 0,
        seen_by: vec![],
    }
}

fn reply() -> Content {
    let quote = Quote {
        kind: MessageKind::Photo,
        server_id: "6001".into(),
        client_id: "6000".into(),
        sender_id: "1000002".into(),
        sender_name: "Ánh".into(),
        text: "Biển".into(),
    };
    Content {
        quote: Some(quote),
        ..text("Đẹp quá")
    }
}

#[tokio::test]
async fn a_reply_names_the_original() {
    let (fake, session) = start().await;
    let answer = Answer::Data(json!({"msgId": "1"}));
    fake.answer("/api/message/quote", answer.clone());
    fake.answer("/api/group/quote", answer);
    let (original, content) = (original(), reply());
    for kind in [ConversationKind::Direct, ConversationKind::Group] {
        let message = Outgoing {
            to: &to(kind),
            client_id: 99,
            content: &content,
            quoted: Some(&original),
            upload: None,
            lifetime_ms: 0,
        };
        let sent = send(&client(), &session, &message).await;
        assert!(matches!(sent, SendOutcome::Accepted { .. }));
    }
    let direct = &fake.bodies("/api/message/quote")[0];
    let attach: Value = serde_json::from_str(direct["qmsgAttach"].as_str().unwrap()).unwrap();
    assert_eq!(attach["href"], "https://p.zdn.vn/a.jpg");
    assert_eq!(attach["thumb"], "https://p.zdn.vn/t.jpg");
    let mut plain = direct.clone();
    plain.as_object_mut().unwrap().remove("qmsgAttach");
    assert_eq!(
        plain,
        json!({"toid": "7", "message": "Đẹp quá", "clientId": 99, "imei": "device-0001", "ttl": 0,
            "qmsgOwner": 1000002, "qmsgId": 6001, "qmsgCliId": 6000, "qmsgType": 32,
            "qmsgTs": 1_766_700_000_001_i64, "qmsg": "Biển"})
    );
    let group = &fake.bodies("/api/group/quote")[0];
    assert_eq!(
        (
            &group["grid"],
            &group["language"],
            &group["visibility"],
            &group["qmsgId"]
        ),
        (&json!("7"), &json!("vi"), &json!(0), &json!(6001))
    );
}

#[tokio::test]
async fn a_reply_to_something_gone_still_names_it() {
    let (fake, session) = start().await;
    fake.answer("/api/message/quote", Answer::Data(json!({"msgId": "1"})));
    let content = reply();
    let message = Outgoing {
        to: &to(ConversationKind::Direct),
        client_id: 99,
        content: &content,
        quoted: None,
        upload: None,
        lifetime_ms: 0,
    };
    send(&client(), &session, &message).await;
    let body = &fake.bodies("/api/message/quote")[0];
    assert_eq!(
        (&body["qmsgType"], &body["qmsg"]),
        (&json!(32), &json!("Biển"))
    );
    assert!(body.get("qmsgAttach").is_none());
}

#[tokio::test]
async fn a_sticker_has_its_own_endpoint() {
    let (fake, session) = start().await;
    fake.answer("/api/message/sticker", Answer::Data(json!({"msgId": "1"})));
    fake.answer("/api/group/sticker", Answer::Data(json!({"msgId": "2"})));
    let content = Content {
        kind: MessageKind::Sticker,
        attachment: Some(Attachment {
            sticker: Some(StickerId {
                id: 26236,
                category: 10134,
                style: 3,
            }),
            ..Attachment::default()
        }),
        ..Content::default()
    };
    for kind in [ConversationKind::Direct, ConversationKind::Group] {
        let message = Outgoing {
            to: &to(kind),
            client_id: 99,
            content: &content,
            quoted: None,
            upload: None,
            lifetime_ms: 0,
        };
        let sent = send(&client(), &session, &message).await;
        assert!(matches!(sent, SendOutcome::Accepted { .. }));
    }
    let common = json!({"stickerId": 26236, "cateId": 10134, "type": 3, "clientId": 99,
        "imei": "device-0001", "ttl": 0, "zsource": -1});
    for (path, field) in [
        ("/api/message/sticker", "toid"),
        ("/api/group/sticker", "grid"),
    ] {
        let mut wanted = common.clone();
        wanted[field] = json!("7");
        assert_eq!(fake.bodies(path), [wanted]);
    }
}

#[tokio::test]
async fn reactions_name_the_message_and_the_icon() {
    let (fake, session) = start().await;
    fake.answer("/api/message/reaction", Answer::Data(json!({})));
    fake.answer("/api/group/reaction", Answer::Data(json!({})));
    let (direct, group) = (to(ConversationKind::Direct), to(ConversationKind::Group));
    send_reaction(&client(), &session, &direct, 5, "6001", 6000, "/-heart")
        .await
        .unwrap();
    send_reaction(&client(), &session, &group, 6, "6001", 6000, "")
        .await
        .unwrap();
    let body = &fake.bodies("/api/message/reaction")[0];
    assert_eq!(
        (&body["toid"], &body["react_list"][0]["clientId"]),
        (&json!("7"), &json!(5))
    );
    let inner = |body: &Value| -> Value {
        serde_json::from_str(body["react_list"][0]["message"].as_str().unwrap()).unwrap()
    };
    assert_eq!(
        inner(body),
        json!({"rMsg": [{"gMsgID": 6001, "cMsgID": 6000, "msgType": 1}], "rIcon": "/-heart", "rType": 5, "source": 6})
    );
    let body = &fake.bodies("/api/group/reaction")[0];
    assert_eq!(
        (&body["grid"], &body["imei"]),
        (&json!("7"), &json!("device-0001"))
    );
    assert_eq!(
        (&inner(body)["rIcon"], &inner(body)["rType"]),
        (&json!(""), &json!(-1))
    );
    let unknown = send_reaction(&client(), &session, &direct, 7, "6001", 6000, "lạ").await;
    assert_eq!(unknown, Err(ErrorCode::Rejected));
}

#[tokio::test]
async fn several_are_recalled_with_one_request() {
    let (fake, session) = start().await;
    let (direct, group) = (to(ConversationKind::Direct), to(ConversationKind::Group));
    let list =
        [(5, "6001", 6000), (6, "6003", 6002)].map(|(request_id, server_id, client_id)| Recalled {
            request_id,
            server_id,
            client_id,
        });
    // The second one is not among those that are gone.
    let answer = json!({"status": 0, "data": {"5": "7001"}});
    for (place, path, whose) in [
        (&direct, "/api/message/multi_undo", "toid"),
        (&group, "/api/group/multi_undomsg", "grid"),
    ] {
        fake.answer(path, Answer::Data(answer.clone()));
        let gone = recall_all(&client(), &session, place, &list, false).await;
        assert_eq!(gone.unwrap(), [true, false]);
        let msgs = json!([
            {"cliMsgId": 5, "cliMsgIdUndo": 6000, "globalMsgId": 6001},
            {"cliMsgId": 6, "cliMsgIdUndo": 6002, "globalMsgId": 6003},
        ]);
        assert_eq!(fake.bodies(path), [json!({whose: "7", "msgs": msgs})]);
    }
}

#[tokio::test]
async fn recalling_and_hiding_name_the_message() {
    let (fake, session) = start().await;
    for path in [
        "/api/message/undo",
        "/api/group/undomsg",
        "/api/message/delete",
        "/api/group/deletemsg",
    ] {
        fake.answer(path, Answer::Data(json!({})));
    }
    let (direct, group) = (to(ConversationKind::Direct), to(ConversationKind::Group));
    recall(&client(), &session, &direct, 5, "6001", 6000, false)
        .await
        .unwrap();
    recall(&client(), &session, &group, 6, "6001", 6000, false)
        .await
        .unwrap();
    assert_eq!(
        fake.bodies("/api/message/undo"),
        [json!({"toid": "7", "msgId": "6001", "clientId": 5, "cliMsgIdUndo": "6000"})]
    );
    assert_eq!(
        fake.bodies("/api/group/undomsg"),
        [
            json!({"grid": "7", "msgId": "6001", "clientId": 6, "cliMsgIdUndo": "6000", "visibility": 0, "imei": "device-0001"})
        ]
    );
    hide(&client(), &session, &direct, 5, "6001", 6000, "1000002")
        .await
        .unwrap();
    hide(&client(), &session, &group, 6, "6001", 6000, "1000002")
        .await
        .unwrap();
    let msgs =
        json!([{"cliMsgId": 6000, "globalMsgId": 6001, "ownerId": "1000002", "destId": "7"}]);
    assert_eq!(
        fake.bodies("/api/message/delete"),
        [json!({"toid": "7", "cliMsgId": 5, "msgs": msgs, "onlyMe": 1, "imei": "device-0001"})]
    );
    assert_eq!(
        fake.bodies("/api/group/deletemsg"),
        [json!({"grid": "7", "cliMsgId": 6, "msgs": msgs, "onlyMe": 1})]
    );
}

#[test]
fn reads_reactions_of_people_and_groups() {
    let icon = |icon: &str, kind: i64| {
        json!({"rMsg": [{"gMsgID": 6001, "cMsgID": 6000}], "rIcon": icon, "rType": kind})
            .to_string()
    };
    let data = json!({
        "reacts": [
            {"uidFrom": "1000002", "idTo": "1000001", "msgId": "1", "ts": "10", "content": icon("/-heart", 5)},
            {"uidFrom": "0", "idTo": "1000002", "msgId": "2", "ts": 11, "content": icon("", 0)},
            {"uidFrom": "1000002", "idTo": "1000001", "msgId": "3", "ts": 12, "content": icon("", -1)},
            {"uidFrom": "1000002", "idTo": "1000001", "msgId": "4", "ts": 13, "content": icon("", 999)},
            {"uidFrom": "1000002", "ts": 14, "content": "hỏng"},
        ],
        "reactGroups": [{"uidFrom": "1000003", "idTo": "2000001", "ts": 15,
            "content": {"rMsg": [{"gMsgID": "6002"}, {"gMsgID": "6003"}], "rIcon": ":o", "rType": 32}}],
    });
    let read = parse_reactions(&data, "1000001");
    let short: Vec<_> = read
        .iter()
        .map(|r| {
            (
                &*r.conversation.remote_id,
                &*r.server_id,
                &*r.user_id,
                &*r.icon,
                r.mine,
                r.ts_ms,
            )
        })
        .collect();
    assert_eq!(
        short,
        [
            ("1000002", "6001", "1000002", "/-heart", false, Some(10)),
            ("1000002", "6001", "1000001", ":>", true, Some(11)),
            ("1000002", "6001", "1000002", "", false, Some(12)),
            ("2000001", "6002", "1000003", ":o", false, Some(15)),
            ("2000001", "6003", "1000003", ":o", false, Some(15)),
        ]
    );
    assert_eq!(read[3].conversation.kind, ConversationKind::Group);
}

#[tokio::test]
async fn an_uploaded_picture_or_file_becomes_a_message() {
    let (fake, session) = start().await;
    let paths = [
        "/api/message/photo_original/send",
        "/api/group/photo_original/send",
        "/api/message/asyncfile/msg",
    ];
    for path in paths {
        fake.answer(path, Answer::Data(json!({"msgId": "9"})));
    }
    let upload = Upload {
        id: "77".into(),
        client_id: None,
        url: "https://f.zdn.vn/n".into(),
        best: "https://f.zdn.vn/h".into(),
        thumb: "https://f.zdn.vn/t".into(),
        checksum: "abc".into(),
    };
    let photo = |count| Content {
        kind: MessageKind::Photo,
        body: "Biển".into(),
        attachment: Some(Attachment {
            width: 12,
            height: 8,
            size: 4000,
            album: "55".into(),
            album_place: 1,
            album_count: count,
            ..Attachment::default()
        }),
        quote: None,
        mentions: vec![],
        styles: vec![],
    };
    let send_it = async |kind, content: &Content| {
        let message = Outgoing {
            to: &to(kind),
            client_id: 99,
            content,
            quoted: None,
            upload: Some(&upload),
            lifetime_ms: 0,
        };
        send(&client(), &session, &message).await
    };
    assert!(matches!(
        send_it(ConversationKind::Direct, &photo(1)).await,
        SendOutcome::Accepted { .. }
    ));
    assert_eq!(
        fake.bodies(paths[0]),
        [
            json!({"toid": "7", "clientId": "99", "imei": "device-0001", "photoId": 77, "desc": "Biển", "width": 12,
            "height": 8, "rawUrl": "https://f.zdn.vn/n", "normalUrl": "https://f.zdn.vn/n", "hdUrl": "https://f.zdn.vn/h",
            "thumbUrl": "https://f.zdn.vn/t", "hdSize": "4000", "zsource": -1, "ttl": 0,
            "jcp": "{\"convertible\":\"jxl\"}"})
        ]
    );
    send_it(ConversationKind::Group, &photo(3)).await;
    let body = &fake.bodies(paths[1])[0];
    assert_eq!(
        (&body["desc"], &body["grid"], &body["oriUrl"]),
        (&json!(""), &json!("7"), &json!("https://f.zdn.vn/n"))
    );
    assert_eq!(
        (
            &body["groupLayoutId"],
            &body["isGroupLayout"],
            &body["idInGroup"],
            &body["totalItemInGroup"]
        ),
        (&json!("55"), &json!(1), &json!(1), &json!(3))
    );
    assert_eq!(
        body["extMsgProp"],
        "{\"groupMediaMsg\":{\"groupLayoutId\":\"55\"}}"
    );

    let file = Content {
        kind: MessageKind::File,
        body: "Kế hoạch.PDF".into(),
        attachment: Some(Attachment {
            name: "Kế hoạch.PDF".into(),
            size: 4000,
            ..Attachment::default()
        }),
        quote: None,
        mentions: vec![],
        styles: vec![],
    };
    send_it(ConversationKind::Direct, &file).await;
    assert_eq!(
        fake.bodies(paths[2]),
        [
            json!({"toid": "7", "clientId": 99, "imei": "device-0001", "fileId": "77", "checksum": "abc", "checksumSha": "",
            "extention": "pdf", "fileExt": "pdf", "totalSize": 4000, "fileSize": "4000", "fileName": "Kế hoạch.PDF",
            "fType": 1, "fileCount": 0, "fdata": "{}", "fileUrl": "https://f.zdn.vn/n", "zsource": -1, "ttl": 0})
        ]
    );
}

#[tokio::test]
async fn a_recording_is_passed_on_by_its_addresses() {
    let (fake, session) = start().await;
    let paths = ["/api/message/forward", "/api/group/forward"];
    for path in paths {
        fake.answer(path, Answer::Data(json!({"msgId": "9"})));
    }
    let upload = Upload {
        url: "https://v.zdn.vn/a.amr".into(),
        best: "https://v.zdn.vn/a.aac".into(),
        ..Upload::default()
    };
    let content = Content {
        kind: MessageKind::Voice,
        attachment: Some(Attachment {
            size: 300,
            duration_ms: 1_200,
            ..Attachment::default()
        }),
        ..Content::default()
    };
    for (kind, path) in [ConversationKind::Direct, ConversationKind::Group]
        .into_iter()
        .zip(paths)
    {
        let message = Outgoing {
            to: &to(kind),
            client_id: 99,
            content: &content,
            quoted: None,
            upload: Some(&upload),
            lifetime_ms: 0,
        };
        assert!(matches!(
            send(&client(), &session, &message).await,
            SendOutcome::Accepted { .. }
        ));
        let mut body = fake.bodies(path)[0].clone();
        let info: Value = serde_json::from_str(body["msgInfo"].as_str().unwrap()).unwrap();
        assert_eq!(
            info,
            json!({"voiceUrl": "https://v.zdn.vn/a.amr", "m4aUrl": "https://v.zdn.vn/a.aac", "fileSize": 300, "duration": 1200})
        );
        body.as_object_mut().unwrap().remove("msgInfo");
        let mut expected =
            json!({"clientId": "99", "imei": "device-0001", "msgType": 3, "ttl": 0, "zsource": -1});
        if kind == ConversationKind::Direct {
            expected["toId"] = json!("7");
        } else {
            expected["grid"] = json!("7");
            expected["visibility"] = json!(0);
        }
        assert_eq!(body, expected);
    }
}

#[tokio::test]
async fn a_message_says_how_long_it_stays() {
    let (fake, session) = start().await;
    for path in [DIRECT, GROUP, "/api/message/sticker"] {
        fake.answer(path, Answer::Data(json!({"msgId": 1})));
    }
    let sticker = Content {
        kind: MessageKind::Sticker,
        attachment: Some(Attachment {
            sticker: Some(StickerId {
                id: 1,
                category: 2,
                style: 3,
            }),
            ..Attachment::default()
        }),
        ..Content::default()
    };
    let words = text("một ngày");
    for (kind, content, path) in [
        (ConversationKind::Direct, &words, DIRECT),
        (ConversationKind::Group, &words, GROUP),
        (ConversationKind::Direct, &sticker, "/api/message/sticker"),
    ] {
        let to = to(kind);
        let message = Outgoing {
            to: &to,
            client_id: 99,
            content,
            quoted: None,
            upload: None,
            lifetime_ms: 86_400_000,
        };
        send(&client(), &session, &message).await;
        assert_eq!(fake.bodies(path)[0]["ttl"], 86_400_000, "{path}");
    }
}
