//! Asking for calls, answering them and ending them. The sound goes another way, see docs/protocol/calls.md.

use std::net::{IpAddr, SocketAddr};

use im_model::ErrorCode;
use im_transport::{AuthorizedSession, HttpClient, Method, Service};
use serde_json::{Value, json};

use crate::content::unfold;
use crate::parse::{id, number};
use crate::rooms::{Partner, Room, room_news};

const CODEC: &str = r#"[{"dynamicFptime":0,"frmPtime":20,"name":"opus/16000/1","payload":112}]"#;
const VOICE: u8 = 1;
const VIDEO: u8 = 3;
/// An invitation that is older was meant for somebody who was here then.
const RINGS_FOR_MS: i64 = 60_000;

const ACCEPTED: i64 = 0;
const DECLINED: i64 = 3;
/// Comes to whoever is called right at the beginning and means nothing.
const NOT_YET: i64 = 5;
const BUSY: i64 = 1;

/// A computer that passes the sound on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Relay {
    pub sound: SocketAddr,
    pub reports: SocketAddr,
    /// The server's `tpType`, which goes back as it came.
    pub kind: i64,
}

/// What both sides need to meet at a relay.
#[derive(Clone, PartialEq, Eq)]
pub struct Meeting {
    pub call: u32,
    /// Short ids, which only calls use.
    pub us: u32,
    pub them: u32,
    /// Whoever has it can take part.
    pub session: String,
    pub relays: Vec<Relay>,
}

/// The session is a secret, and addresses are nobody's business.
impl std::fmt::Debug for Meeting {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Meeting({} relays)", self.relays.len())
    }
}

/// How well a relay was reached.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reach {
    pub answers: u32,
    pub ms: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CallNews {
    Invited(Box<Invitation>),
    /// Their devices ring.
    Rings(u32),
    /// Picked up, at the relay that they have chosen if they say so.
    Accepted {
        call: u32,
        relay: Option<SocketAddr>,
    },
    /// Declined, busy, or nobody there.
    Refused {
        call: u32,
        busy: bool,
    },
    /// Given up, or hung up.
    Over(u32),
    /// They want to turn a call without pictures into one with them.
    WantsPictures(u32),
    /// Their microphone was turned on or off.
    Microphone {
        call: u32,
        on: bool,
    },
    /// Their camera was turned on or off.
    Camera {
        call: u32,
        on: bool,
    },
    /// Something about those in a call of a group.
    Partners {
        call: u32,
        people: Vec<Partner>,
    },
}

/// Somebody calls us.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invitation {
    pub caller: String,
    pub is_video: bool,
    /// The addresses of the relays come from whoever calls. Nothing may be sent there before the
    /// person has picked up, or anyone could learn where we are by calling.
    pub meeting: Meeting,
    /// Only for a call in a group. `caller` is empty there if nobody knows them.
    pub room: Option<Room>,
}

/// Asks for a call without letting it ring. `number` has to be new.
pub async fn ask_for_call(
    http: &HttpClient,
    session: &AuthorizedSession,
    person: &str,
    number: u32,
    is_video: bool,
) -> Result<Meeting, ErrorCode> {
    let body = json!({
        "calleeId": person, "callId": number, "codec": "[]",
        "typeRequest": if is_video { VIDEO } else { VOICE },
        "imei": session.identity.device_id,
    });
    let data = ask(http, session, "/api/voicecall/requestcall", &body).await?;
    let meeting = Meeting {
        call: short(&data["id"]).unwrap_or(number),
        us: first(&data, &["fromId", "callerId"]).ok_or(ErrorCode::Internal)?,
        them: first(&data, &["toId", "calleeId"]).ok_or(ErrorCode::Internal)?,
        session: text(&data, &["sessId", "session"])
            .or_else(|| text(&data["callSetting"], &["session"]))
            .ok_or(ErrorCode::Internal)?,
        relays: relays(&data),
    };
    if meeting.relays.is_empty() {
        return Err(ErrorCode::Internal);
    }
    Ok(meeting)
}

/// Lets it ring, once a relay has welcomed us. `reached` belongs to the relays in their order.
pub async fn invite(
    http: &HttpClient,
    session: &AuthorizedSession,
    person: &str,
    meeting: &Meeting,
    relay: Relay,
    reached: &[Reach],
    is_video: bool,
) -> Result<(), ErrorCode> {
    let body = json!({
        "calleeId": person, "callId": meeting.call, "codec": CODEC, "session": meeting.session,
        "rtpAddress": relay.sound.to_string(), "rtcpAddress": relay.reports.to_string(),
        "extendData": abilities(&meeting.relays, Some(reached), is_video), "subCommand": 3,
        "imei": session.identity.device_id,
    });
    ask(http, session, "/api/voicecall/request", &body).await?;
    Ok(())
}

/// Tells the caller that it rings here.
pub async fn tell_ringing(
    http: &HttpClient,
    session: &AuthorizedSession,
    caller: &str,
    call: u32,
) -> Result<(), ErrorCode> {
    let body = json!({
        "callerId": caller, "callId": call, "status": ACCEPTED, "imei": session.identity.device_id,
    });
    ask(http, session, "/api/voicecall/ringring", &body).await?;
    Ok(())
}

pub async fn accept_call(
    http: &HttpClient,
    session: &AuthorizedSession,
    invitation: &Invitation,
    relay: Relay,
) -> Result<(), ErrorCode> {
    let meeting = &invitation.meeting;
    let body = json!({
        "callerId": invitation.caller, "callId": meeting.call, "status": ACCEPTED, "codec": CODEC,
        "rtpAddress": relay.sound.to_string(), "rtcpAddress": relay.reports.to_string(),
        "session_id": meeting.session, "extendData": abilities(&[relay], None, invitation.is_video), "subCommand": 3,
        "imei": session.identity.device_id,
    });
    ask(http, session, "/api/voicecall/answer", &body).await?;
    Ok(())
}

/// `busy` is for whoever calls while we are talking to somebody else.
pub async fn decline_call(
    http: &HttpClient,
    session: &AuthorizedSession,
    invitation: &Invitation,
    busy: bool,
) -> Result<(), ErrorCode> {
    let meeting = &invitation.meeting;
    let relay = meeting.relays.first();
    let address = |of: fn(&Relay) -> SocketAddr| relay.map(|relay| of(relay).to_string());
    let body = json!({
        "callerId": invitation.caller, "callId": meeting.call, "status": if busy { BUSY } else { DECLINED }, "codec": "",
        "rtpAddress": address(|relay| relay.sound), "rtcpAddress": address(|relay| relay.reports),
        "session_id": meeting.session, "imei": session.identity.device_id,
    });
    ask(http, session, "/api/voicecall/answer", &body).await?;
    Ok(())
}

/// Tells whoever picked up that we know.
pub async fn confirm_call(
    http: &HttpClient,
    session: &AuthorizedSession,
    person: &str,
    call: u32,
) -> Result<(), ErrorCode> {
    let body = json!({
        "calleeId": person, "callId": call, "status": ACCEPTED, "imei": session.identity.device_id,
    });
    ask(http, session, "/api/voicecall/answerack", &body).await?;
    Ok(())
}

/// Before anybody has picked up.
pub async fn give_up_call(
    http: &HttpClient,
    session: &AuthorizedSession,
    person: &str,
    call: u32,
) -> Result<(), ErrorCode> {
    let body = json!({
        "callerId": person, "callId": call, "callType": VOICE, "status": 0,
        "imei": session.identity.device_id,
    });
    ask(http, session, "/api/voicecall/cancel", &body).await?;
    Ok(())
}

/// Turns a call without pictures into one with them, or agrees when the other side does.
pub async fn show_pictures(
    http: &HttpClient,
    session: &AuthorizedSession,
    person: &str,
    call: u32,
) -> Result<(), ErrorCode> {
    let body = json!({
        "calleeId": person, "toId": person, "uidTo": person, "callId": call, "status": 1,
        "imei": session.identity.device_id,
    });
    ask(http, session, "/api/voicecall/requestaudio2video", &body).await?;
    Ok(())
}

/// Tells the other side whether they can see and hear us.
pub async fn tell_devices(
    http: &HttpClient,
    session: &AuthorizedSession,
    person: &str,
    call: u32,
    shows: bool,
    muted: bool,
) -> Result<(), ErrorCode> {
    let body = json!({
        "calleeId": person, "callId": call, "isOnCam": i32::from(shows),
        "isOnMic": i32::from(muted), "data": "", "imei": session.identity.device_id,
    });
    ask(http, session, "/api/voicecall/conf", &body).await?;
    Ok(())
}

/// Tells the other side that what they see now is a screen, or no longer.
pub async fn tell_of_screen(
    http: &HttpClient,
    session: &AuthorizedSession,
    person: &str,
    call: u32,
    is_screen: bool,
) -> Result<(), ErrorCode> {
    let body = json!({"uidTo": person, "callId": call, "status": i32::from(is_screen)});
    ask(http, session, "/api/voicecall/requestsharescreen", &body).await?;
    Ok(())
}

/// Lets the other side wait, or goes on. The official client for computers can send this but has no button for it, so what
/// their side makes of it is not known.
pub async fn tell_of_hold(
    http: &HttpClient,
    session: &AuthorizedSession,
    person: &str,
    held: bool,
) -> Result<(), ErrorCode> {
    let path = if held {
        "/api/voicecall/holdreq"
    } else {
        "/api/voicecall/unholdreq"
    };
    ask(http, session, path, &json!({"toId": person})).await?;
    Ok(())
}

pub async fn hang_up_call(
    http: &HttpClient,
    session: &AuthorizedSession,
    person: &str,
    call: u32,
) -> Result<(), ErrorCode> {
    let body = json!({
        "uidTo": person, "callId": call, "status": 3, "imei": session.identity.device_id,
    });
    ask(http, session, "/api/voicecall/endcall", &body).await?;
    Ok(())
}

/// How a call went, for whoever reads the conversation later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallResult {
    /// So many seconds long.
    Talked(u32),
    /// We called, and it never rang.
    Unreached,
    /// We called, and nobody picked up before one of us gave up.
    Unanswered,
    /// We called, and the other side was in another call.
    Busy,
    /// We called, and the other side did not want to.
    Declined,
    /// They called, and gave up.
    GivenUp,
    /// They called, and nobody picked up.
    Missed,
    /// They called, and we did not want to.
    DeclinedHere,
    /// They called and we picked up, but nothing came of it.
    Failed,
}

impl CallResult {
    /// See "The report" in docs/protocol/calls.md.
    pub(crate) fn status(self) -> u32 {
        match self {
            Self::Talked(_) => 50,
            Self::Unreached => 103,
            Self::Unanswered => 104,
            Self::Busy => 105,
            Self::Declined => 106,
            Self::GivenUp => 158,
            Self::Missed => 159,
            Self::DeclinedHere => 160,
            Self::Failed => 162,
        }
    }

    pub(crate) fn seconds(self) -> u32 {
        match self {
            Self::Talked(seconds) => seconds,
            _ => 0,
        }
    }
}

/// Without it the call does not stand in our conversation: the service writes that message for whoever has told it.
pub async fn report_call(
    http: &HttpClient,
    session: &AuthorizedSession,
    person: &str,
    call: u32,
    by_us: bool,
    result: CallResult,
) -> Result<(), ErrorCode> {
    let body = json!({
        "call_id": call, "partner_id": person, "status": result.status(), "logdata": "{}", "duration": result.seconds(),
        "role": by_us, "imei": session.identity.device_id,
    });
    ask(http, session, "/api/voicecall/logendcall", &body).await?;
    Ok(())
}

pub(crate) async fn ask(
    http: &HttpClient,
    session: &AuthorizedSession,
    path: &'static str,
    body: &Value,
) -> Result<Value, ErrorCode> {
    let data = http
        .call(session, Service::Call, Method::Get, path, Some(body))
        .await?;
    let data = unfold(&data);
    match number(&data["status"]) {
        None | Some(0) => Ok(data),
        Some(status) => {
            log::info!("{path}: status {status}");
            Err(ErrorCode::Rejected)
        }
    }
}

/// What we can do. The official client also tells its own addresses here, for a direct connection.
/// Ours stay with the relay.
fn abilities(relays: &[Relay], reached: Option<&[Reach]>, is_video: bool) -> String {
    let address = |relay: &Relay| {
        json!({
            "rtp": relay.sound.to_string(), "rtcp": relay.reports.to_string(), "rtpIPv6": "",
            "rtcpIPv6": "", "tpType": relay.kind,
        })
    };
    let mut abilities = json!({
        "callType": i32::from(is_video), "fecTP": 0, "gccAudio": 1, "gccEarlyCall": 0, "gccMode": 1, "gccSVLR": 1,
        "maxFT": 60, "newZrtc": 1, "numServers": reached.map_or(0, <[_]>::len), "p2p": [],
        "packetMode": 2, "platform": 2, "sP2P": 0, "spTcp": 0, "srtcp": 0, "srtpMode": 0,
        "supportCallBusy": 1, "supportHevcDecode": 0, "tpType": 0,
        "serverAddr": Value::from_iter(relays.iter().map(address)),
        "video": {"codec": [{"name": "h264", "payload": 97}]},
    });
    if let Some(reached) = reached {
        let results = relays.iter().zip(reached).map(|(relay, reach)| {
            let mut result = address(relay);
            result["recv"] = json!(reach.answers);
            result["rtt"] = json!(reach.ms);
            result["spTcp"] = json!(0);
            result
        });
        abilities["serverResult"] = Value::from_iter(results);
    } else {
        abilities["select2side"] = json!(1);
    }
    abilities.to_string()
}

/// Reads one control of the socket. `own_id` is ours: calls that we make on another device are told
/// to us as well.
pub(crate) fn call_news(content: &Value, own_id: &str, now_ms: i64) -> Option<CallNews> {
    if content["act_type"] != "voip" {
        return None;
    }
    let act = content["act"].as_str()?;
    let data = unfold(&content["data"]);
    if act.starts_with("group_") {
        return room_news(act, &data, own_id, now_ms);
    }
    let params = unfold(&data["params"]);
    let call = first(&data, &["callId", "id"])?;
    match act {
        "request" => {
            let caller = id(&data["uidN"]).filter(|caller| caller != own_id)?;
            if !is_recent(&data["ts"], now_ms) {
                return None;
            }
            let session =
                text(&params, &["sessId", "session"]).or_else(|| text(&data, &["session"]))?;
            let abilities = unfold(&params["extendData"]);
            let is_video = [&params["zrtc_config"]["callType"], &data["callType"]]
                .into_iter()
                .find_map(number)
                .is_some_and(|kind| kind == 3)
                || number(&abilities["callType"]) == Some(1);
            Some(CallNews::Invited(Box::new(Invitation {
                caller,
                is_video,
                meeting: Meeting {
                    call,
                    us: first(&data, &["uidTo", "toId", "calleeId"])?,
                    them: first(&data, &["uidFrom", "fromId", "callerId"])?,
                    session,
                    relays: relays(&params),
                },
                room: None,
            })))
        }
        "ring_ring" => Some(CallNews::Rings(call)),
        "answer" => match number(&data["status"]).unwrap_or(ACCEPTED) {
            ACCEPTED => {
                let chosen = text(&params, &["rtpSerIp", "rtpIP"]);
                let relay = chosen.and_then(|address| relay_address(&address));
                Some(CallNews::Accepted { call, relay })
            }
            NOT_YET => None,
            status => Some(CallNews::Refused {
                call,
                busy: status == BUSY,
            }),
        },
        "end_call" | "cancel" => Some(CallNews::Over(call)),
        "mute_audio" => number(&data["type"]).map(|kind| CallNews::Microphone {
            call,
            on: kind == 0,
        }),
        "onoff_camera" => number(&data["type"]).map(|kind| CallNews::Camera {
            call,
            on: kind != 0,
        }),
        "requestaudio2video" | "req_audio2video" | "audio2video" | "switch_video" => {
            Some(CallNews::WantsPictures(call))
        }
        _ => {
            // Such as when they put us on hold: nobody knows its name yet.
            log_unknown(act);
            None
        }
    }
}

pub(crate) fn log_unknown(act: &str) {
    let is_name = act.len() < 40 && act.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    log::info!(
        "call: an event of an unknown kind, {}",
        if is_name { act } else { "?" }
    );
}

/// Whether whoever calls is likely to be still there. The service tells seconds or milliseconds.
pub(crate) fn is_recent(sent: &Value, now_ms: i64) -> bool {
    number(sent).is_some_and(|sent| {
        let sent_ms = if sent < 10_000_000_000 {
            sent.saturating_mul(1000)
        } else {
            sent
        };
        now_ms.saturating_sub(sent_ms).saturating_abs() <= RINGS_FOR_MS
    })
}

/// Every one only once, the one that was chosen first.
pub(crate) fn relays(data: &Value) -> Vec<Relay> {
    let abilities = unfold(&data["extendData"]);
    let lists = [
        &data["servers"],
        &data["callSetting"]["servers"],
        &abilities["serverAddr"],
    ];
    let listed = lists.into_iter().filter_map(Value::as_array).flatten();
    let mut relays: Vec<Relay> = Vec::new();
    for entry in [data].into_iter().chain(listed) {
        let address = |names: &[&str]| relay_address(&text(entry, names)?);
        let Some(sound) = address(&["rtpaddr", "rtp", "rtpIP", "rtpAddress", "rtpSerIp"]) else {
            continue;
        };
        if relays.iter().all(|relay| relay.sound != sound) {
            relays.push(Relay {
                sound,
                reports: address(&["rtcpaddr", "rtcp", "rtcpIP", "rtcpAddress"]).unwrap_or(sound),
                kind: number(&entry["tpType"]).unwrap_or(0),
            });
        }
    }
    relays
}

/// Only addresses on the internet: whoever calls us must not make us talk to a device at home.
fn relay_address(text: &str) -> Option<SocketAddr> {
    let address: SocketAddr = text.trim().parse().ok()?;
    let is_public = match address.ip() {
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            let is_shared = a == 100 && (64..128).contains(&b);
            !(ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_multicast()
                || ip.is_broadcast()
                || a == 0
                || a >= 240
                || is_shared)
        }
        // The service has these too, but nobody has seen one in use.
        IpAddr::V6(_) => false,
    };
    (is_public && address.port() != 0).then_some(address)
}

pub(crate) fn first(data: &Value, names: &[&str]) -> Option<u32> {
    names.iter().find_map(|name| short(&data[*name]))
}

pub(crate) fn short(value: &Value) -> Option<u32> {
    let number = number(value).and_then(|number| u32::try_from(number).ok());
    number.filter(|number| *number != 0)
}

pub(crate) fn text(data: &Value, names: &[&str]) -> Option<String> {
    names.iter().find_map(|name| {
        let text = data[*name].as_str()?.trim();
        (!text.is_empty()).then(|| text.to_owned())
    })
}
