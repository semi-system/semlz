//! Things to be done that everyone in a conversation is reminded of. See
//! `contract/http/group_board`.

use im_model::{ConversationId, ConversationKind, ErrorCode, Reminder, Repeat};
use im_transport::{AuthorizedSession, HttpClient, Method, Service, ServiceError};
use serde_json::{Value, json};

use crate::content::unfold;
use crate::parse::{id, number};

const PER_PAGE: u32 = 20;
/// What the server says instead of sending an empty list.
const NONE: i64 = -1;
const REPEATS: [Repeat; 4] = [
    Repeat::Never,
    Repeat::Daily,
    Repeat::Weekly,
    Repeat::Monthly,
];

/// The next one first.
pub async fn reminders(
    http: &HttpClient,
    session: &AuthorizedSession,
    of: &ConversationId,
) -> Result<Vec<Reminder>, ErrorCode> {
    let direct = of.kind == ConversationKind::Direct;
    let page = json!({
        if direct { "uid" } else { "group_id" }: of.remote_id,
        "board_type": 1, "page": 1, "count": PER_PAGE, "last_id": 0, "last_type": 0,
    });
    let body = json!({"objectData": page.to_string(), "imei": session.identity.device_id});
    let path = if direct {
        "/api/board/oneone/list"
    } else {
        "/api/board/listReminder"
    };
    let answer = http
        .call(session, Service::Board, Method::Get, path, Some(&body))
        .await;
    let data = match answer {
        Err(ServiceError::Refused { code: NONE, .. }) => return Ok(Vec::new()),
        answer => answer?,
    };
    let list = [&data, &data["items"], &data["reminders"]];
    let list = list.into_iter().find_map(Value::as_array);
    let mut reminders: Vec<_> = list
        .into_iter()
        .flatten()
        .filter_map(|entry| read(entry, &session.remote_uid))
        .collect();
    reminders.sort_by_key(|reminder| reminder.start_ms);
    Ok(reminders)
}

fn read(entry: &Value, self_uid: &str) -> Option<Reminder> {
    // Of groups they are topics among others, wrapped once more.
    let entry = if entry["data"].is_null() {
        entry.clone()
    } else {
        unfold(&entry["data"])
    };
    let first = |names: [&str; 2]| names.iter().find_map(|name| id(&entry[*name]));
    let repeat = number(&entry["repeat"]).and_then(|n| usize::try_from(n).ok());
    let title = unfold(&entry["params"])["title"]
        .as_str()?
        .trim()
        .to_owned();
    Some(Reminder {
        id: first(["reminderId", "id"])?,
        title,
        start_ms: number(&entry["startTime"]).filter(|start| *start > 0)?,
        repeat: repeat
            .and_then(|n| REPEATS.get(n).copied())
            .unwrap_or_default(),
        ours: first(["creatorUid", "creatorId"]).is_none_or(|uid| uid == self_uid),
    })
}

/// Everyone in the conversation hears of it.
pub async fn create_reminder(
    http: &HttpClient,
    session: &AuthorizedSession,
    of: &ConversationId,
    title: &str,
    start_ms: i64,
    repeat: Repeat,
) -> Result<(), ErrorCode> {
    let repeat = REPEATS.iter().position(|other| *other == repeat);
    let what = json!({"title": title});
    let device = &session.identity.device_id;
    let (path, body) = if of.kind == ConversationKind::Direct {
        let reminder = json!({
            "toUid": of.remote_id, "type": 0, "color": COLOR, "emoji": EMOJI, "startTime": start_ms,
            "duration": -1, "params": what, "needPin": false, "repeat": repeat,
            "creatorUid": session.remote_uid, "src": 1,
        });
        let body = json!({"objectData": reminder.to_string(), "imei": device});
        ("/api/board/oneone/create", body)
    } else {
        let body = json!({
            "grid": of.remote_id, "type": 0, "color": COLOR, "emoji": EMOJI, "startTime": start_ms,
            "duration": -1, "params": what.to_string(), "repeat": repeat, "src": 1, "imei": device,
            "pinAct": 0,
        });
        ("/api/board/topic/createv2", body)
    };
    http.call(session, Service::Board, Method::Post, path, Some(&body))
        .await?;
    Ok(())
}

pub async fn remove_reminder(
    http: &HttpClient,
    session: &AuthorizedSession,
    of: &ConversationId,
    reminder: &str,
) -> Result<(), ErrorCode> {
    let (path, body) = if of.kind == ConversationKind::Direct {
        let body = json!({"uid": of.remote_id, "reminderId": reminder});
        ("/api/board/oneone/remove", body)
    } else {
        let device = &session.identity.device_id;
        let body = json!({"grid": of.remote_id, "topicId": reminder, "imei": device});
        ("/api/board/topic/remove", body)
    };
    http.call(session, Service::Board, Method::Post, path, Some(&body))
        .await?;
    Ok(())
}

/// How it looks on phones.
const COLOR: i32 = -16_245_706;
const EMOJI: &str = "⏰";
