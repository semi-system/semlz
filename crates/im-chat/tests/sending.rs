mod common;

use std::collections::HashSet;
use std::sync::Arc;

use common::{Answer, client, session, start};
use im_chat::{ClientIds, SendOutcome, group_history, preload, send_text};
use im_model::{ConversationId, ConversationKind, ErrorCode};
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
    fake.answer(
        "/api/preloadconvers/get-last-msgs",
        Answer::Data(messages.clone()),
    );
    fake.answer("/api/group/history", Answer::Data(messages));

    let latest = preload(&client(), &session).await.unwrap();
    assert_eq!(latest.len(), 7);
    let history = group_history(&client(), &session, "2000001", 50)
        .await
        .unwrap();
    assert!(latest.iter().chain(&history).all(|m| !m.live));
    assert_eq!(
        fake.bodies("/api/preloadconvers/get-last-msgs")[0]["threadIdLocalMsgId"],
        "{}"
    );
    assert_eq!(fake.bodies("/api/group/history")[0]["grid"], "2000001");

    fake.answer("/api/group/history", Answer::Error(600));
    let error = group_history(&client(), &session, "2000001", 50)
        .await
        .unwrap_err();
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
