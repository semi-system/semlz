use im_model::{ConversationId, ConversationKind, MessageKind, clean_name};
use im_store::{IncomingMessage, Recalled};
use serde_json::Value;

use crate::content;

/// Reads `msgs` and `groupMsgs`: see "Incoming messages" in docs/protocol/messages.md. Entries that make
/// no sense are left out. `live` tells newly arrived messages from history.
pub fn parse_messages(data: &Value, self_uid: &str, live: bool) -> Vec<IncomingMessage> {
    let list = |name: &str, kind| {
        let entries = data[name].as_array().into_iter().flatten();
        entries.filter_map(move |entry| parse(entry, kind, self_uid, live))
    };
    let messages: Vec<_> = list("msgs", ConversationKind::Direct)
        .chain(list("groupMsgs", ConversationKind::Group))
        .collect();
    let count = |name: &str| data[name].as_array().map_or(0, Vec::len);
    let total = count("msgs") + count("groupMsgs");
    if messages.len() < total {
        log::info!("understood {} of {total} entries", messages.len());
    }
    messages
}

fn parse(
    entry: &Value,
    kind: ConversationKind,
    self_uid: &str,
    live: bool,
) -> Option<IncomingMessage> {
    let server_id = id(&entry["msgId"])?;
    if entry["msgType"] == "chat.delete" {
        return None; // Something was hidden on another device of ours.
    }
    // The service itself sends what happens to a poll, and says inside who did it.
    let who = (entry["msgType"] == "group.poll")
        .then(|| content::unfold(&content::unfold(&entry["content"])["params"])["uid"].take());
    let is_plain = |uid: &String| uid.bytes().all(|byte| byte.is_ascii_digit());
    let who = who.as_ref().and_then(id).filter(is_plain);
    let sender = who.or_else(|| id(&entry["uidFrom"]));
    let outgoing = sender.as_deref().is_none_or(|uid| uid == self_uid);
    if outgoing && entry["uidFrom"].is_null() {
        return None; // Without a sender nobody can tell whose message it is.
    }
    let remote_id = match (kind, outgoing) {
        (ConversationKind::Direct, false) => sender.clone()?,
        _ => id(&entry["idTo"])?,
    };
    let content = content::read(entry);
    // Whoever was in a call, or declined it, knows of it.
    let live = live && (content.kind != MessageKind::Call || content.body.ends_with(" missed"));
    Some(IncomingMessage {
        conversation: ConversationId { kind, remote_id },
        server_id,
        client_id: number(&entry["cliMsgId"])
            .and_then(|n| u64::try_from(n).ok())
            .filter(|n| *n > 0),
        sender_id: sender.unwrap_or_else(|| self_uid.to_owned()),
        sender_name: clean_name(entry["dName"].as_str().unwrap_or_default()),
        raw: (content.kind == MessageKind::Unsupported).then(|| entry.to_string()),
        kind: content.kind,
        body: content.body,
        attachment: content.attachment,
        quote: content.quote,
        mentions: content.mentions,
        styles: content.styles,
        ts_ms: number(&entry["ts"])?,
        outgoing,
        live,
        recalls: recalls(entry),
        lifetime_ms: number(&entry["ttl"]).unwrap_or(0).max(0),
    })
}

/// See "Recalling" in docs/protocol/messages.md.
fn recalls(entry: &Value) -> Option<Recalled> {
    // The official client treats a deletion for everyone the same as a recall: both take the message back.
    if entry["msgType"] != "chat.undo" && entry["msgType"] != "chat.delete.everyone" {
        return None;
    }
    let content = content::unfold(&entry["content"]);
    let first = |names: &[&str]| names.iter().find_map(|name| id(&content[*name]));
    let server_id = first(&["globalMsgId", "msgId", "realMsgId", "undoMsgId", "srcMsgId"]);
    let client_id = first(&["cliMsgId", "clientId"]).and_then(|id| id.parse().ok());
    (server_id.is_some() || client_id.is_some()).then_some(Recalled {
        server_id,
        client_id,
    })
}

/// Ids arrive as text or as numbers; zero stands for "none", or for ourselves.
pub(crate) fn id(value: &Value) -> Option<String> {
    let text = match value {
        Value::String(text) => text.trim().to_owned(),
        Value::Number(number) => number.to_string(),
        _ => return None,
    };
    (!text.is_empty() && text != "0").then_some(text)
}

pub(crate) fn number(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str()?.trim().parse().ok())
}
