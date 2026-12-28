//! Polls and notes of groups. See `contract/http/group` and `contract/http/group_board`.

use im_model::{BoardItem, ErrorCode, Note, Poll, PollOption, PollRules};
use im_transport::{AuthorizedSession, HttpClient, Method, Service, ServiceError};
use serde_json::{Value, json};

use crate::content::unfold;
use crate::parse::{id, number};

const PER_PAGE: u32 = 50;
const NONE: i64 = -1;
/// As the server counts what is on a board.
const NOTE: i64 = 1;
const POLL: i64 = 3;
/// How notes look on phones.
const COLOR: i32 = -16_777_216;

/// The latest polls and notes of a group.
pub async fn board(
    http: &HttpClient,
    session: &AuthorizedSession,
    group: &str,
) -> Result<Vec<BoardItem>, ErrorCode> {
    let body = json!({
        "group_id": group, "board_type": 0, "page": 1, "count": PER_PAGE, "last_id": 0, "last_type": 0,
        "imei": session.identity.device_id,
    });
    let path = "/api/board/list";
    let answer = http.call(session, Service::Board, Method::Get, path, Some(&body));
    let data = match answer.await {
        Err(ServiceError::Refused { code: NONE, .. }) => return Ok(Vec::new()),
        answer => answer?,
    };
    let items = data["items"].as_array().into_iter().flatten();
    let items = items.filter_map(|item| {
        let (about, me) = (unfold(&item["data"]), &*session.remote_uid);
        match number(&item["boardType"])? {
            POLL => read_poll(&about, me).map(BoardItem::Poll),
            NOTE => read_note(&about, me).map(BoardItem::Note),
            _ => None,
        }
    });
    Ok(items.collect())
}

fn read_poll(about: &Value, me: &str) -> Option<Poll> {
    let is = |name: &str| about[name] == true || about[name] == 1;
    Some(Poll {
        id: number(&about["poll_id"])?,
        question: about["question"].as_str()?.trim().to_owned(),
        options: read_options(&about["options"], me),
        voters: count(&about["num_vote"]),
        rules: PollRules {
            several: is("allow_multi_choices"),
            extendable: is("allow_add_new_option"),
            anonymous: is("is_anonymous"),
            hidden: is("is_hide_vote_preview"),
            closes_ms: number(&about["expired_time"]).unwrap_or(0).max(0),
        },
        closed: is("closed"),
        ours: id(&about["creator"]).is_some_and(|creator| creator == me),
        created_ms: number(&about["created_time"]).unwrap_or(0),
    })
}

fn count(value: &Value) -> u32 {
    number(value).and_then(|n| n.try_into().ok()).unwrap_or(0)
}

fn read_options(options: &Value, me: &str) -> Vec<PollOption> {
    let options = options.as_array().into_iter().flatten();
    let options = options.filter_map(|option| {
        let voters = option["voters"].as_array().into_iter().flatten();
        Some(PollOption {
            id: number(&option["option_id"])?,
            text: option["content"].as_str()?.trim().to_owned(),
            votes: count(&option["votes"]),
            ours: option["voted"] == true || option["voted"] == 1,
            voters: voters.filter_map(id).filter(|voter| voter != me).collect(),
        })
    });
    options.collect()
}

fn read_note(about: &Value, me: &str) -> Option<Note> {
    // Reminders are on the same board, and have a time.
    if number(&about["startTime"]).is_some_and(|start| start > 0) {
        return None;
    }
    let text = unfold(&about["params"])["title"]
        .as_str()?
        .trim()
        .to_owned();
    let creator = id(&about["creatorId"]).unwrap_or_default();
    Some(Note {
        id: id(&about["id"])?,
        text,
        ours: creator == me,
        creator,
        created_ms: number(&about["createTime"]).unwrap_or(0),
    })
}

/// Everyone in the group gets it as a message.
pub async fn create_poll(
    http: &HttpClient,
    session: &AuthorizedSession,
    group: &str,
    question: &str,
    options: &[String],
    rules: &PollRules,
) -> Result<(), ErrorCode> {
    let options: Vec<_> = options.iter().map(|option| option.trim()).collect();
    let mut different = options.clone();
    different.sort_unstable();
    different.dedup();
    let question = question.trim();
    if question.is_empty()
        || options.len() < 2
        || different.len() < options.len()
        || different.contains(&"")
    {
        return Err(ErrorCode::Rejected);
    }
    let body = json!({
        "group_id": group, "question": question, "options": options, "expired_time": rules.closes_ms, "pinAct": false,
        "allow_multi_choices": rules.several, "allow_add_new_option": rules.extendable,
        "is_hide_vote_preview": rules.hidden, "is_anonymous": rules.anonymous, "poll_type": 0, "src": 1,
        "imei": session.identity.device_id,
    });
    let path = "/api/poll/create";
    http.call(session, Service::Group, Method::Post, path, Some(&body))
        .await?;
    Ok(())
}

pub async fn poll(
    http: &HttpClient,
    session: &AuthorizedSession,
    poll: i64,
) -> Result<Poll, ErrorCode> {
    let body = json!({"poll_id": poll, "imei": session.identity.device_id});
    let path = "/api/poll/detail";
    let answer = http.call(session, Service::Group, Method::Post, path, Some(&body));
    read_poll(&answer.await?, &session.remote_uid).ok_or(ErrorCode::NotFound)
}

/// Chooses exactly these answers, or none.
pub async fn vote(
    http: &HttpClient,
    session: &AuthorizedSession,
    poll: i64,
    options: &[i64],
) -> Result<(), ErrorCode> {
    let body = json!({"poll_id": poll, "option_ids": options, "imei": session.identity.device_id});
    let path = "/api/poll/vote";
    http.call(session, Service::Group, Method::Get, path, Some(&body))
        .await?;
    Ok(())
}

/// Adds an answer to a poll that allows it. `chosen` are the ones we have chosen so far.
pub async fn add_option(
    http: &HttpClient,
    session: &AuthorizedSession,
    poll: i64,
    text: &str,
    chosen: &[i64],
) -> Result<(), ErrorCode> {
    if text.trim().is_empty() {
        return Err(ErrorCode::Rejected);
    }
    let options = json!([{"voted": false, "content": text.trim()}]);
    let body = json!({
        "poll_id": poll, "new_options": options.to_string(), "voted_option_ids": chosen,
    });
    let path = "/api/poll/option/add";
    http.call(session, Service::Group, Method::Get, path, Some(&body))
        .await?;
    Ok(())
}

/// Nobody can choose anything afterwards. For whoever asked, and those who manage the group.
pub async fn close_poll(
    http: &HttpClient,
    session: &AuthorizedSession,
    poll: i64,
) -> Result<(), ErrorCode> {
    let body = json!({"poll_id": poll, "imei": session.identity.device_id});
    let path = "/api/poll/end";
    http.call(session, Service::Group, Method::Post, path, Some(&body))
        .await?;
    Ok(())
}

/// Shows a poll at the end of its conversation again.
pub async fn share_poll(
    http: &HttpClient,
    session: &AuthorizedSession,
    poll: i64,
) -> Result<(), ErrorCode> {
    let body = json!({"poll_id": poll, "imei": session.identity.device_id});
    let path = "/api/poll/share";
    http.call(session, Service::Group, Method::Post, path, Some(&body))
        .await?;
    Ok(())
}

/// Writes a new note, or changes the one with that id. [`crate::remove_reminder`] removes notes too.
pub async fn save_note(
    http: &HttpClient,
    session: &AuthorizedSession,
    group: &str,
    note: Option<&str>,
    text: &str,
) -> Result<(), ErrorCode> {
    if text.trim().is_empty() {
        return Err(ErrorCode::Rejected);
    }
    let what = json!({"title": text.trim()}).to_string();
    let mut body = json!({
        "grid": group, "type": 0, "color": COLOR, "emoji": "", "startTime": -1, "duration": -1, "params": what,
        "repeat": 0, "imei": session.identity.device_id,
    });
    let path = if let Some(note) = note {
        body["topicId"] = json!(note);
        body["pinAct"] = json!(2);
        "/api/board/topic/updatev2"
    } else {
        body["src"] = json!(1);
        body["pinAct"] = json!(0);
        "/api/board/topic/createv2"
    };
    http.call(session, Service::Board, Method::Post, path, Some(&body))
        .await?;
    Ok(())
}
