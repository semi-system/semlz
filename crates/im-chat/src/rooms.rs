//! Calls in groups: being asked into one, and what is told while it goes on. See "In a group" in docs/protocol/calls.md.

use std::time::Duration;

use im_model::ErrorCode;
use im_transport::{AuthorizedSession, HttpClient};
use serde_json::{Value, json};

use crate::calls::{
    CallNews, Invitation, Meeting, ask, first, is_recent, log_unknown, relays, short, text,
};
use crate::content::unfold;
use crate::parse::{id, number};

const ACCEPTED: i64 = 0;
const DECLINED: i64 = 3;
/// Means nothing yet, as between two.
const NOT_YET: i64 = 5;
/// The state of somebody who takes part.
const TAKES_PART: i64 = 7;
/// Of a microphone or a camera.
const ON: i64 = 0;
const OFF: i64 = 1;
/// How often the service wants to hear of us if it does not say.
const EVERY: Duration = Duration::from_secs(10);

/// What a call in a group has beside one between two.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Room {
    /// The conversation, or empty if the service has not said which one.
    pub group: String,
    /// The short id of the group, which goes back as it came.
    number: i64,
    /// Whose call it is. Goes back with everything that we say.
    pub host: u32,
    /// How often the service wants to hear that we are still there.
    pub every: Duration,
    pub people: Vec<Partner>,
}

/// What was told about somebody in a room. Whatever was not said is `None`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Partner {
    /// A short one, as in [`Meeting::us`].
    pub id: u32,
    /// The id that everything but calls uses.
    pub person: Option<String>,
    pub takes_part: Option<bool>,
    pub is_silent: Option<bool>,
}

/// Tells the others that it rings here.
pub async fn ring_in_room(
    http: &HttpClient,
    session: &AuthorizedSession,
    call: u32,
    room: &Room,
) -> Result<(), ErrorCode> {
    let data = json!({"extraData": "", "status": ACCEPTED, "callType": 0});
    say(
        http,
        session,
        "/api/voicecall/group/ringring",
        call,
        room,
        &data,
    )
    .await
}

/// Goes in, or does not want to.
pub async fn answer_room(
    http: &HttpClient,
    session: &AuthorizedSession,
    call: u32,
    room: &Room,
    accepts: bool,
) -> Result<(), ErrorCode> {
    let status = if accepts { ACCEPTED } else { DECLINED };
    let data = json!({
        "extendData": "", "codec": "", "status": status, "callType": 0, "groupId": room.number,
    });
    say(
        http,
        session,
        "/api/voicecall/group/answer",
        call,
        room,
        &data,
    )
    .await
}

/// The others go on without us.
pub async fn leave_room(
    http: &HttpClient,
    session: &AuthorizedSession,
    call: u32,
    room: &Room,
    seconds: u64,
) -> Result<(), ErrorCode> {
    let data = json!({
        "status": TAKES_PART, "extraData": "", "duration": seconds, "callType": 0, "groupId": room.number,
    });
    say(
        http,
        session,
        "/api/voicecall/group/endcall",
        call,
        room,
        &data,
    )
    .await
}

/// Tells the service that we are still there, or the others as well if something is different now.
pub async fn tell_room(
    http: &HttpClient,
    session: &AuthorizedSession,
    meeting: &Meeting,
    room: &Room,
    is_silent: bool,
    to_all: bool,
) -> Result<(), ErrorCode> {
    let path = if to_all {
        "/api/voicecall/group/broadcast"
    } else {
        "/api/voicecall/group/ping"
    };
    let body = json!({
        "callId": meeting.call, "hostCall": room.host, "userId": meeting.us, "callstate": TAKES_PART,
        "audiostate": if is_silent { OFF } else { ON }, "videostate": OFF,
    });
    ask(http, session, path, &body).await.map(|_| ())
}

async fn say(
    http: &HttpClient,
    session: &AuthorizedSession,
    path: &'static str,
    call: u32,
    room: &Room,
    data: &Value,
) -> Result<(), ErrorCode> {
    let body = json!({"callId": call, "hostCall": room.host, "data": data.to_string()});
    ask(http, session, path, &body).await.map(|_| ())
}

/// Reads one event about a call in a group. `None` for those that need no answer.
pub(crate) fn room_news(act: &str, data: &Value, own_id: &str, now_ms: i64) -> Option<CallNews> {
    let params = unfold(&data["params"]);
    let call = first(data, &["id", "callId"]).or_else(|| first(&params, &["id", "callId"]))?;
    let mut people = Vec::new();
    for part in [data, &params] {
        people.extend(partners(part));
    }
    let who = first(data, &["fromId", "userId"]).or_else(|| first(&params, &["userId", "fromId"]));
    let someone = |takes_part: Option<bool>| {
        let silent = [data, &params]
            .into_iter()
            .find_map(|part| state(part, &["audioState", "audiostate"]));
        who.map(|id| Partner {
            id,
            person: None,
            takes_part,
            is_silent: silent.map(|state| state != ON),
        })
    };
    match act {
        "group_request" => return invited(call, data, people, own_id, now_ms),
        "group_cancel" => return Some(CallNews::Over(call)),
        "group_answer" => match number(&data["status"]).unwrap_or(ACCEPTED) {
            NOT_YET => return None,
            status => people.extend(someone(Some(status == ACCEPTED))),
        },
        "group_end_call" => people.extend(someone(Some(false))),
        "group_broadcast" => people.extend(someone(None)),
        "group_add_user" | "group_notify" => {}
        "group_ring_ring" | "group_answer_ack" | "group_broadcast_config" => return None,
        _ => {
            log_unknown(act);
            return None;
        }
    }
    (!people.is_empty()).then_some(CallNews::Partners { call, people })
}

fn invited(
    call: u32,
    data: &Value,
    people: Vec<Partner>,
    own_id: &str,
    now_ms: i64,
) -> Option<CallNews> {
    if !is_recent(&data["ts"], now_ms) {
        return None;
    }
    let host = first(data, &["hostCall"])?;
    let from = first(data, &["fromId"]).unwrap_or(host);
    let us = first(data, &["receiverId"])?;
    let is_from = |partner: &&Partner| partner.id == from && partner.person.is_some();
    let caller = people.iter().find(is_from);
    let caller = caller.and_then(|caller| caller.person.clone());
    // From another device of ours.
    if from == us || caller.as_deref() == Some(own_id) {
        return None;
    }
    let setting = unfold(&data["callSetting"]);
    let seconds = number(&data["interval"]).and_then(|seconds| u64::try_from(seconds).ok());
    Some(CallNews::Invited(Box::new(Invitation {
        caller: caller.unwrap_or_default(),
        // 6 for whoever begins it, 1 for whoever is asked.
        is_video: number(&data["callType"]).is_some_and(|kind| kind == 6 || kind == 1),
        meeting: Meeting {
            call,
            us,
            them: from,
            session: text(&setting, &["session"])?,
            relays: relays(&setting),
        },
        room: Some(Room {
            group: id(&data["groupNoiseId"]).unwrap_or_default(),
            number: number(&data["groupId"]).unwrap_or(0),
            host,
            // Nobody has seen its unit: whoever says 5000 means the same as 5.
            every: seconds
                .filter(|seconds| *seconds > 0)
                .map_or(EVERY, |every| {
                    let every = if every < 1000 { every } else { every / 1000 };
                    Duration::from_secs(every.clamp(2, 60))
                }),
            people,
        }),
    })))
}

/// Everybody that is named, and what everything but calls knows them by.
fn partners(part: &Value) -> Vec<Partner> {
    let listed = unfold(&part["partnerInfo"]);
    let mut people: Vec<Partner> = listed
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            Some(Partner {
                id: first(entry, &["userId"])?,
                person: None,
                // The others are still being called, or nobody knows. Who goes is told in another way.
                takes_part: (state(entry, &["callState"]) == Some(TAKES_PART)).then_some(true),
                is_silent: state(entry, &["audioState"]).map(|state| state != ON),
            })
        })
        .collect();
    let names = unfold(&part["mapNoiseId"]);
    for (key, value) in names.as_object().into_iter().flatten() {
        // Which of both is the short one is not certain, but only one of them fits.
        let (key, value) = (Value::from(key.as_str()), value);
        let Some((short, long)) = [(&key, value), (value, &key)]
            .into_iter()
            .find_map(|(a, b)| Some((short(a)?, id(b)?)))
        else {
            continue;
        };
        match people.iter_mut().find(|partner| partner.id == short) {
            Some(partner) => partner.person = Some(long),
            None => people.push(Partner {
                id: short,
                person: Some(long),
                ..Partner::default()
            }),
        }
    }
    people
}

fn state(part: &Value, names: &[&str]) -> Option<i64> {
    names.iter().find_map(|name| number(&part[*name]))
}
