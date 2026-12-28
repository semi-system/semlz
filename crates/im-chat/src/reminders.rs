//! Things to be done that everyone in a conversation is reminded of. See
//! `contract/http/group_board`.

use im_model::{ConversationId, ConversationKind, ErrorCode, Reminder, Repeat};
use im_transport::{AuthorizedSession, HttpClient, Method, Service, ServiceError};
use serde_json::{Value, json};

use crate::content::{small, unfold};
use crate::parse::{id, number};

const PER_PAGE: u32 = 20;
/// What the server says instead of sending an empty list.
const NONE: i64 = -1;
const COMES: i64 = 1;
const STAYS_AWAY: i64 = 2;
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
    let maker = first(["creatorUid", "creatorId"]);
    let answers = &entry["responseMem"];
    Some(Reminder {
        id: first(["reminderId", "id"])?,
        title,
        start_ms: number(&entry["startTime"]).filter(|start| *start > 0)?,
        repeat: repeat
            .and_then(|n| REPEATS.get(n).copied())
            .unwrap_or_default(),
        ours: maker.as_ref().is_none_or(|uid| uid == self_uid),
        maker: maker.unwrap_or_else(|| self_uid.to_owned()),
        yes: small(&answers["acceptMember"]),
        no: small(&answers["rejectMember"]),
        answer: match number(&answers["myResp"]) {
            Some(COMES) => Some(true),
            Some(STAYS_AWAY) => Some(false),
            _ => None,
        },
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

/// Everyone in the conversation hears of this as well.
pub async fn change_reminder(
    http: &HttpClient,
    session: &AuthorizedSession,
    of: &ConversationId,
    old: &Reminder,
    title: &str,
    start_ms: i64,
    repeat: Repeat,
) -> Result<(), ErrorCode> {
    let repeat = REPEATS.iter().position(|other| *other == repeat);
    let what = json!({"title": title});
    let (path, body) = if of.kind == ConversationKind::Direct {
        let reminder = json!({
            "toUid": of.remote_id, "type": 0, "color": COLOR, "emoji": EMOJI, "startTime": start_ms,
            "duration": -1, "params": what, "needPin": false, "repeat": repeat,
            "creatorUid": old.maker, "reminderId": old.id,
        });
        let body = json!({"objectData": reminder.to_string()});
        ("/api/board/oneone/update", body)
    } else {
        let body = json!({
            "grid": of.remote_id, "type": 0, "color": COLOR, "emoji": EMOJI, "startTime": start_ms,
            "duration": -1, "params": what.to_string(), "topicId": old.id, "repeat": repeat,
            "imei": session.identity.device_id, "pinAct": 2,
        });
        ("/api/board/topic/updatev2", body)
    };
    http.call(session, Service::Board, Method::Post, path, Some(&body))
        .await?;
    Ok(())
}

/// Tells a group whether we come.
pub async fn answer_reminder(
    http: &HttpClient,
    session: &AuthorizedSession,
    group: &str,
    reminder: &str,
    comes: bool,
) -> Result<(), ErrorCode> {
    let body = json!({
        "grid": group, "type": if comes { COMES } else { STAYS_AWAY }, "eventId": reminder,
        "imei": session.identity.device_id,
    });
    let path = "/api/board/topic/updateEventResponse";
    http.call(session, Service::Board, Method::Post, path, Some(&body))
        .await?;
    Ok(())
}

/// The ids of those in a group who come, and of those who do not.
pub async fn reminder_answers(
    http: &HttpClient,
    session: &AuthorizedSession,
    reminder: &str,
) -> Result<(Vec<String>, Vec<String>), ErrorCode> {
    let body = json!({"eventId": reminder});
    let path = "/api/board/topic/listResponseEvent";
    let data = http
        .call(session, Service::Board, Method::Get, path, Some(&body))
        .await?;
    let people = |name: &str| {
        let list = data[name].as_array().into_iter().flatten();
        list.filter_map(id).collect()
    };
    Ok((people("acceptMember"), people("rejectMember")))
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
