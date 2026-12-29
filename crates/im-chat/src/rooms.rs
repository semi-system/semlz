//! Calls in groups: being asked into one, and what is told while it goes on. See "In a group" in docs/protocol/calls.md.

use std::time::Duration;

use im_model::ErrorCode;
use im_transport::{AuthorizedSession, HttpClient};
use serde_json::{Value, json};

use crate::calls::{
    CallNews, CallResult, Invitation, Meeting, Relay, ask, first, is_recent, log_unknown, relays,
    short, text,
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
/// With us. More are not let in, unless the service says so to whoever signs in.
pub const MOST_IN_ROOM: usize = 5;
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
    /// Who is who, as the service has told it to whoever begins the call.
    names: Value,
}

/// A group to be called, and who of it.
#[derive(Clone, Copy, Debug)]
pub struct Called<'a> {
    pub group: &'a str,
    pub name: &'a str,
    pub avatar: &'a str,
    pub people: &'a [String],
}

impl Called<'_> {
    /// The service wants a list written as a text.
    fn list(&self) -> String {
        json!(self.people).to_string()
    }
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

/// Asks for a call in a group without letting it ring. `number` has to be new.
pub async fn ask_for_room(
    http: &HttpClient,
    session: &AuthorizedSession,
    called: Called<'_>,
    number_of_call: u32,
) -> Result<(Meeting, Room), ErrorCode> {
    let data = json!({
        "groupAvatar": called.avatar, "groupName": called.name, "groupId": called.group,
        "noiseId": called.group, "maxUsers": MOST_IN_ROOM, "extraData": "",
    });
    let body = json!({
        "groupId": called.group, "callId": number_of_call, "typeRequest": 0, "data": data.to_string(),
        "partners": called.list(),
    });
    let path = "/api/voicecall/group/requestcall";
    let answer = ask(http, session, path, &body).await?;
    let setting = unfold(&answer["callSetting"]);
    let us = first(&answer, &["fromId", "hostCall", "callerId", "ownerId"]);
    let relays = relays(&setting);
    let (Some(us), Some(session), false) = (us, text(&setting, &["session"]), relays.is_empty())
    else {
        // Nobody has seen such an answer yet. The names of its fields are nobody's secret.
        let names = |part: &Value| {
            Vec::from_iter(
                part.as_object()
                    .into_iter()
                    .flat_map(|part| part.keys().cloned()),
            )
        };
        log::info!(
            "call: a room without {:?} {:?}",
            names(&answer),
            names(&setting)
        );
        return Err(ErrorCode::Internal);
    };
    let meeting = Meeting {
        call: first(&answer, &["callId", "id"]).unwrap_or(number_of_call),
        us,
        them: 0,
        session,
        relays,
    };
    let names = unfold(&answer["noise"]);
    let room = Room {
        group: called.group.to_owned(),
        number: number(&answer["groupId"]).unwrap_or(0),
        host: first(&answer, &["hostCall"]).unwrap_or(us),
        every: every(&answer["interval"]),
        people: partners(&json!({"mapNoiseId": names, "partnerInfo": answer["partnerInfo"]})),
        names,
    };
    Ok((meeting, room))
}

/// Lets it ring, once a relay has welcomed us.
pub async fn invite_to_room(
    http: &HttpClient,
    session: &AuthorizedSession,
    called: Called<'_>,
    meeting: &Meeting,
    room: &Room,
    relay: Relay,
) -> Result<(), ErrorCode> {
    let way = json!({
        "codec": "", "extendData": "", "rtpAddress": relay.sound.to_string(),
        "rtcpAddress": relay.reports.to_string(), "rtpAddressIPv6": "", "rtcpAddressIPv6": "",
    });
    let data = json!({
        "noiseId": room.names, "hostCall": room.host, "groupName": called.name, "groupAvatar": called.avatar,
        "maxUsers": MOST_IN_ROOM, "data": way.to_string(),
    });
    let body = json!({
        "callId": meeting.call, "callType": 0, "data": data.to_string(), "session": meeting.session,
        "partners": called.list(), "groupId": called.group,
    });
    ask(http, session, "/api/voicecall/group/request", &body)
        .await
        .map(|_| ())
}

/// Before anybody has come.
pub async fn give_up_room(
    http: &HttpClient,
    session: &AuthorizedSession,
    call: u32,
    room: &Room,
) -> Result<(), ErrorCode> {
    let data = json!({"extraData": "", "duration": 0, "callType": 0, "groupId": room.number});
    say(
        http,
        session,
        "/api/voicecall/group/cancel",
        call,
        room,
        &data,
    )
    .await
}

/// How it went, from whoever has begun the call. `began_ms` is 0 if nobody came.
pub async fn report_room(
    http: &HttpClient,
    session: &AuthorizedSession,
    call: u32,
    room: &Room,
    people: &[String],
    result: CallResult,
    began_ms: u64,
) -> Result<(), ErrorCode> {
    let body = json!({
        "callId": call, "callType": 0, "data": "", "duration": result.seconds(), "hostCall": room.host,
        "partners": json!(people).to_string(), "status": result.status(), "joinTime": began_ms,
    });
    ask(http, session, "/api/voicecall/group/finish", &body)
        .await
        .map(|_| ())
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
        "group_ring_ring" => return Some(CallNews::Rings(call)),
        "group_answer_ack" | "group_broadcast_config" => return None,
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
            every: every(&data["interval"]),
            names: Value::Null,
            people,
        }),
    })))
}

/// Nobody has seen its unit: whoever says 5000 means the same as 5.
fn every(interval: &Value) -> Duration {
    let interval = number(interval).and_then(|interval| u64::try_from(interval).ok());
    interval.filter(|every| *every > 0).map_or(EVERY, |every| {
        let every = if every < 1000 { every } else { every / 1000 };
        Duration::from_secs(every.clamp(2, 60))
    })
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
