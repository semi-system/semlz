//! See "Seen and typing" in docs/protocol/messages.md.

use im_model::{ConversationId, ConversationKind, ErrorCode, MessageKind, MessageRow};
use im_store::{Progress, Receipt};
use im_transport::{AuthorizedSession, HttpClient, Method, Service, shape};
use serde_json::{Value, json};

use crate::content::unfold;
use crate::parse::{id, number};

/// What people have received and seen, and what we have read elsewhere. Of groups only the
/// latter. `cmd` and `sub` are those of the frame.
pub fn parse_receipts(cmd: u16, sub: u8, data: &Value, self_uid: &str) -> Vec<Receipt> {
    let list = |name: &str| data[name].as_array().into_iter().flatten();
    let listed = |entry: &Value, name: &str| {
        let list = entry[name].as_array().into_iter().flatten();
        list.filter_map(id).find(|uid| uid != self_uid)
    };
    let person = |entry: &Value| {
        let ids = [&entry["uidFrom"], &entry["idTo"]];
        let named = ids.into_iter().filter_map(id).find(|uid| uid != self_uid);
        let other = named
            .or_else(|| listed(entry, "deliveredUids"))
            .or_else(|| listed(entry, "seenUids"))?;
        Some(direct(other))
    };
    let group = |entry: &Value| {
        ["groupId", "grid"]
            .iter()
            .find_map(|name| id(&entry[*name]))
    };
    let receipt = |entry: &Value, progress, conversation| {
        let named = ["realMsgId", "lastMsgId", "msgId"];
        let server_id = named.iter().find_map(|name| id(&entry[*name]));
        let ts_ms = number(&entry["ts"]).filter(|ts| *ts > 0);
        (server_id.is_some() || ts_ms.is_some()).then_some(Receipt {
            conversation,
            progress,
            people: Vec::new(),
            server_id,
            ts_ms,
        })
    };
    // With this sub-command the first list tells what was seen, too.
    let delivered = if (cmd, sub) == (502, 2) {
        Progress::Seen
    } else {
        Progress::Delivered
    };
    let theirs = [("delivereds", delivered), ("seens", Progress::Seen)];
    let theirs = theirs.into_iter().flat_map(|(name, progress)| {
        list(name).filter_map(move |entry| {
            let entry = unfold(entry);
            if group(&entry).is_some() {
                return None;
            }
            let seen = number(&entry["seen"]).is_some_and(|seen| seen > 0);
            let progress = if seen || listed(&entry, "seenUids").is_some() {
                Progress::Seen
            } else {
                progress
            };
            let read = person(&entry).and_then(|person| receipt(&entry, progress, person));
            if read.is_none() {
                log::info!("{name} {cmd}/{sub} not understood: {}", shape(&entry));
            }
            read
        })
    });
    let in_groups = [
        ("delivereds", Progress::Delivered),
        ("groupSeens", Progress::Seen),
    ];
    let in_groups = in_groups.into_iter().flat_map(|(name, progress)| {
        list(name).filter_map(move |entry| {
            let entry = unfold(entry);
            let conversation = ConversationId {
                kind: ConversationKind::Group,
                remote_id: group(&entry)?,
            };
            let seen_by = entry["seenUids"].as_array().into_iter().flatten();
            let people: Vec<_> = seen_by
                .filter_map(id)
                .filter(|uid| uid != self_uid)
                .collect();
            // The list of ourselves alone says nothing.
            let progress = match (people.is_empty(), progress) {
                (false, _) => Progress::Seen,
                (true, Progress::Delivered) if listed(&entry, "deliveredUids").is_some() => {
                    Progress::Delivered
                }
                _ => return None,
            };
            let read = receipt(&entry, progress, conversation)?;
            Some(Receipt { people, ..read })
        })
    });
    let ours = list("clearUnreads").filter_map(|entry| {
        let entry = unfold(entry);
        let conversation = match group(&entry) {
            Some(remote_id) => ConversationId {
                kind: ConversationKind::Group,
                remote_id,
            },
            None => person(&entry)?,
        };
        receipt(&entry, Progress::ReadByUs, conversation)
    });
    theirs.chain(in_groups).chain(ours).collect()
}

/// Where someone is writing right now, and who.
pub fn parse_typing(data: &Value, self_uid: &str) -> Vec<(ConversationId, String)> {
    let actions = data["actions"].as_array().into_iter().flatten();
    let typing = actions.filter(|action| action["act_type"] == "typing");
    typing
        .filter_map(|action| {
            // The service leaves out the braces.
            let who = match action["data"].as_str() {
                Some(text) if !text.trim_start().starts_with('{') => {
                    serde_json::from_str(&format!("{{{text}}}")).unwrap_or_default()
                }
                _ => unfold(&action["data"]),
            };
            let uid = id(&who["uid"]).filter(|uid| uid != self_uid)?;
            let conversation = match id(&who["gid"]) {
                Some(remote_id) => ConversationId {
                    kind: ConversationKind::Group,
                    remote_id,
                },
                None => direct(uid.clone()),
            };
            Some((conversation, uid))
        })
        .collect()
}

fn direct(remote_id: String) -> ConversationId {
    ConversationId {
        kind: ConversationKind::Direct,
        remote_id,
    }
}

/// Tells the others that we have seen everything up to this message of theirs.
pub async fn tell_seen(
    http: &HttpClient,
    session: &AuthorizedSession,
    to: &ConversationId,
    latest: &MessageRow,
) -> Result<(), ErrorCode> {
    let Some(server_id) = &latest.server_id else {
        return Ok(());
    };
    let kind = match latest.kind {
        MessageKind::Text | MessageKind::Unsupported => "webchat",
        MessageKind::Photo => "chat.photo",
        MessageKind::Sticker => "chat.sticker",
        MessageKind::File => "share.file",
        MessageKind::Voice => "chat.voice",
        MessageKind::Video => "chat.video.msg",
        MessageKind::Gif => "chat.gif",
        MessageKind::Link | MessageKind::Contact | MessageKind::Call => "chat.recommended",
        MessageKind::Location => "chat.location.new",
        MessageKind::Notice | MessageKind::Reminder => "chat.ecard",
        MessageKind::BankCard | MessageKind::Drawn => "chat.webcontent",
        MessageKind::Poll => "group.poll",
    };
    let direct = to.kind == ConversationKind::Direct;
    let client_id = latest
        .client_id
        .map_or_else(|| server_id.clone(), |id| id.to_string());
    let message = json!({
        "cmi": client_id, "gmi": server_id, "si": latest.sender_id,
        "di": if direct { "0" } else { &to.remote_id }, "mt": kind, "st": 0, "at": 0, "cmd": 0, "ts": latest.ts_ms,
    });
    let mut infos = json!({"data": [message]});
    infos[if direct { "senderId" } else { "grid" }] = json!(to.remote_id);
    let body = json!({"msgInfos": infos.to_string(), "imei": session.identity.device_id});
    let (service, path) = if direct {
        (Service::Chat, "/api/message/seenv2")
    } else {
        (Service::Group, "/api/group/seenv2")
    };
    http.call(session, service, Method::Post, path, Some(&body))
        .await?;
    Ok(())
}

pub async fn tell_typing(
    http: &HttpClient,
    session: &AuthorizedSession,
    to: &ConversationId,
) -> Result<(), ErrorCode> {
    let device = &session.identity.device_id;
    let (service, path, body) = match to.kind {
        ConversationKind::Direct => (
            Service::Chat,
            "/api/message/typing",
            json!({"toid": to.remote_id, "destType": 3, "imei": device}),
        ),
        ConversationKind::Group => (
            Service::Group,
            "/api/group/typing",
            json!({"grid": to.remote_id, "imei": device}),
        ),
    };
    http.call(session, service, Method::Post, path, Some(&body))
        .await?;
    Ok(())
}
