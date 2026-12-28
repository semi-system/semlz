//! Messages that everyone in a conversation keeps in sight. See `contract/http/group_board` and
//! `contract/http/friend_board`.

use im_model::{ConversationId, ConversationKind, ErrorCode, Pin, Quote};
use im_transport::{AuthorizedSession, HttpClient, Method, Service, ServiceError};
use serde_json::{Value, json};

use crate::content::{kind_from, kind_number, small, unfold};
use crate::parse::{id, number};

/// What stands on a board: a message, and not a note or a poll.
const MESSAGE: i64 = 2;
/// What a group says that has never had any.
const NONE: i64 = 265;
/// How they look on phones.
const COLOR: i32 = -16_777_216;
/// Only the beginning of a long text is of use.
const LETTERS: usize = 200;

/// In the order of the server. The number is the state of the list, which a change has to name.
async fn list(
    http: &HttpClient,
    session: &AuthorizedSession,
    of: &ConversationId,
) -> Result<(Vec<Pin>, i64), ErrorCode> {
    let device = &session.identity.device_id;
    let (service, path, body) = if of.kind == ConversationKind::Direct {
        let body = json!({"conversationId": of.remote_id, "version": 0, "imei": device});
        (Service::FriendBoard, "/api/friendboard/list", body)
    } else {
        let body = json!({"groupId": of.remote_id, "boardVersion": 0, "imei": device});
        (Service::Board, "/api/board/pin/list", body)
    };
    let answer = http.call(session, service, Method::Get, path, Some(&body));
    let answer = match answer.await {
        Err(ServiceError::Refused { code: NONE, .. }) => return Ok((Vec::new(), 0)),
        answer => answer?,
    };
    let version = ["boardVersion", "version"];
    let version = version.iter().find_map(|name| number(&answer[*name]));
    let entries = [&answer["items"], &answer["data"]];
    let entries = entries.into_iter().find_map(Value::as_array);
    let pins = entries.into_iter().flatten().filter_map(read).collect();
    Ok((pins, version.unwrap_or(0)))
}

fn read(entry: &Value) -> Option<Pin> {
    let about = unfold(&entry["params"]);
    let known = |name: &str| id(&about[name]).filter(|id| id != "0").unwrap_or_default();
    let words = |name: &str| about[name].as_str().unwrap_or_default().trim().to_owned();
    let message = Quote {
        kind: kind_from(small(&about["msg_type"])),
        server_id: known("global_msg_id"),
        client_id: known("client_msg_id"),
        sender_id: known("senderUid"),
        sender_name: words("senderName"),
        text: words("title"),
    };
    let found = !message.server_id.is_empty() && number(&entry["type"]) == Some(MESSAGE);
    found.then_some(Pin {
        id: id(&entry["id"])?,
        message,
        creator: id(&entry["creatorId"]).unwrap_or_default(),
        created_ms: number(&entry["createTime"]).unwrap_or(0),
    })
}

pub async fn pins(
    http: &HttpClient,
    session: &AuthorizedSession,
    of: &ConversationId,
) -> Result<Vec<Pin>, ErrorCode> {
    Ok(list(http, session, of).await?.0)
}

/// Everyone in the conversation sees it. The server refuses more than a few.
pub async fn pin(
    http: &HttpClient,
    session: &AuthorizedSession,
    of: &ConversationId,
    message: &Quote,
) -> Result<(), ErrorCode> {
    let title: String = message.text.trim().chars().take(LETTERS).collect();
    let about = json!({
        "client_msg_id": message.client_id, "global_msg_id": message.server_id,
        "msg_type": kind_number(message.kind), "senderName": message.sender_name,
        "senderUid": message.sender_id, "title": title,
    });
    let mut topic = json!({
        "type": MESSAGE, "color": COLOR, "emoji": "", "startTime": -1, "duration": -1, "repeat": 0,
        "pinAct": 1, "params": about.to_string(),
    });
    let device = &session.identity.device_id;
    let answer = if of.kind == ConversationKind::Direct {
        topic["src"] = json!(-1);
        let version = list(http, session, of).await?.1;
        let body = json!({
            "conversationId": of.remote_id, "topic": topic, "version": version, "lang": "vi",
            "imei": device,
        });
        let path = "/api/friendboard/create";
        let call = http.call(
            session,
            Service::FriendBoard,
            Method::Get,
            path,
            Some(&body),
        );
        call.await
    } else {
        topic["src"] = json!(1);
        topic["grid"] = json!(of.remote_id);
        topic["imei"] = json!(device);
        let path = "/api/board/topic/createv2";
        let call = http.call(session, Service::Board, Method::Post, path, Some(&topic));
        call.await
    };
    answer?;
    Ok(())
}

/// `pin` is the id of the pin.
pub async fn unpin(
    http: &HttpClient,
    session: &AuthorizedSession,
    of: &ConversationId,
    pin: &str,
) -> Result<(), ErrorCode> {
    let version = list(http, session, of).await?.1;
    let device = &session.identity.device_id;
    let topics = json!([{"topicId": pin, "topicType": MESSAGE}]);
    let (service, path, body) = if of.kind == ConversationKind::Direct {
        let body = json!({
            "conversationId": of.remote_id, "topics": topics, "version": version, "lang": "vi",
            "imei": device,
        });
        (Service::FriendBoard, "/api/friendboard/multi_unpin", body)
    } else {
        let body = json!({
            "grid": of.remote_id, "topics": topics, "boardVersion": version, "imei": device,
        });
        (Service::Board, "/api/board/multi_unpin", body)
    };
    http.call(session, service, Method::Get, path, Some(&body))
        .await?;
    Ok(())
}
