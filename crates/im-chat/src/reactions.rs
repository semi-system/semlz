use im_model::{ConversationId, ConversationKind, ErrorCode};
use im_store::ReactionEvent;
use im_transport::{AuthorizedSession, HttpClient, Method, Service};
use serde_json::{Value, json};

use crate::content::unfold;
use crate::parse::{id, number};
use crate::send::wire_id;

/// The server's codes for icons and their numbers: see "Reactions" in docs/protocol/messages.md.
// One of them ends with a space on the wire, but nowhere else.
const ICONS: [(&str, i64); 6] = [
    ("/-heart", 5),
    ("/-strong", 3),
    (":>", 0),
    (":o", 32),
    (":-(( ", 2),
    (":-h", 20),
];
const NONE: i64 = -1;

/// Reads `reacts` and `reactGroups`. Entries that make no sense are left out.
pub fn parse_reactions(data: &Value, self_uid: &str) -> Vec<ReactionEvent> {
    let list = |name: &str, kind| {
        let entries = data[name].as_array().into_iter().flatten();
        entries.flat_map(move |entry| parse(entry, kind, self_uid))
    };
    let read: Vec<_> = list("reacts", ConversationKind::Direct)
        .chain(list("reactGroups", ConversationKind::Group))
        .collect();
    if !read.is_empty() {
        let taken_back = read.iter().filter(|event| event.icon.is_empty()).count();
        let mine = read.iter().filter(|event| event.mine).count();
        log::info!(
            "{} reactions, {mine} of them ours, {taken_back} taken back",
            read.len()
        );
    }
    read
}

fn parse(entry: &Value, kind: ConversationKind, self_uid: &str) -> Vec<ReactionEvent> {
    let content = unfold(&entry["content"]);
    let read = || {
        let sender = id(&entry["uidFrom"]).unwrap_or_else(|| self_uid.to_owned());
        let mine = sender == self_uid;
        let remote_id = match (kind, mine) {
            (ConversationKind::Direct, false) => sender.clone(),
            _ => id(&entry["idTo"])?,
        };
        let icon = match (
            content["rIcon"].as_str().unwrap_or(""),
            number(&content["rType"])?,
        ) {
            ("", NONE) => "",
            ("", number) => ICONS
                .iter()
                .find(|(_, other)| *other == number)?
                .0
                .trim_end(),
            (icon, _) => icon.trim_end(),
        };
        Some(ReactionEvent {
            conversation: ConversationId { kind, remote_id },
            server_id: String::new(),
            user_id: sender,
            icon: icon.to_owned(),
            mine,
            ts_ms: Some(number(&entry["ts"])?),
        })
    };
    let targets = content["rMsg"].as_array().into_iter().flatten();
    let targets = targets.filter_map(|target| id(&target["gMsgID"]));
    let Some(event) = read() else { return vec![] };
    targets
        .map(|server_id| ReactionEvent {
            server_id,
            ..event.clone()
        })
        .collect()
}

/// Reacts to a message, or takes back all of our reactions to it if `icon` is empty.
pub async fn send_reaction(
    http: &HttpClient,
    session: &AuthorizedSession,
    to: &ConversationId,
    request_id: u64,
    server_id: &str,
    client_id: u64,
    icon: &str,
) -> Result<(), ErrorCode> {
    let known = ICONS.iter().find(|(name, _)| name.trim_end() == icon);
    let (icon, number) = match known {
        Some((name, number)) => (*name, *number),
        None if icon.is_empty() => ("", NONE),
        None => return Err(ErrorCode::Rejected),
    };
    let message = json!({
        "rMsg": [{"gMsgID": wire_id(server_id), "cMsgID": client_id, "msgType": 1}],
        "rIcon": icon, "rType": number, "source": 6,
    });
    let list = json!([{"message": message.to_string(), "clientId": request_id}]);
    let (path, body) = match to.kind {
        ConversationKind::Direct => (
            "/api/message/reaction",
            json!({"react_list": list, "toid": to.remote_id}),
        ),
        ConversationKind::Group => (
            "/api/group/reaction",
            json!({"react_list": list, "grid": to.remote_id, "imei": session.identity.device_id}),
        ),
    };
    http.call(session, Service::Reaction, Method::Post, path, Some(&body))
        .await?;
    Ok(())
}
