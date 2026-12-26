use im_model::{ConversationId, ConversationKind, MessageKind};
use im_store::{IncomingMessage, Recalled};
use serde_json::Value;

const UNSUPPORTED: &str = "Tin nhắn chưa được hỗ trợ";
const END_TO_END: &str = "Tin nhắn mã hóa đầu cuối chưa được hỗ trợ";

/// Reads `msgs` and `groupMsgs`: see "Tin đến" in docs/protocol/messages.md. Entries that make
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
    let sender = id(&entry["uidFrom"]);
    let outgoing = sender.as_deref().is_none_or(|uid| uid == self_uid);
    if outgoing && entry["uidFrom"].is_null() {
        return None; // Without a sender nobody can tell whose message it is.
    }
    let remote_id = match (kind, outgoing) {
        (ConversationKind::Direct, false) => sender.clone()?,
        _ => id(&entry["idTo"])?,
    };
    let (message_kind, body) = content(entry);
    Some(IncomingMessage {
        conversation: ConversationId { kind, remote_id },
        server_id,
        client_id: number(&entry["cliMsgId"])
            .and_then(|n| u64::try_from(n).ok())
            .filter(|n| *n > 0),
        sender_id: sender.unwrap_or_else(|| self_uid.to_owned()),
        sender_name: entry["dName"].as_str().unwrap_or_default().to_owned(),
        raw: (message_kind == MessageKind::Unsupported).then(|| entry.to_string()),
        kind: message_kind,
        body,
        ts_ms: number(&entry["ts"])?,
        outgoing,
        live,
        recalls: recalls(entry),
    })
}

/// See "Thu hồi" in docs/protocol/messages.md.
fn recalls(entry: &Value) -> Option<Recalled> {
    if entry["msgType"] != "chat.undo" {
        return None;
    }
    let content = match entry["content"].as_str() {
        Some(text) => &serde_json::from_str(text).ok()?,
        None => &entry["content"],
    };
    let first = |names: &[&str]| names.iter().find_map(|name| id(&content[*name]));
    let server_id = first(&["globalMsgId", "msgId", "realMsgId", "undoMsgId", "srcMsgId"]);
    let client_id = first(&["cliMsgId", "clientId"]).and_then(|id| id.parse().ok());
    (server_id.is_some() || client_id.is_some()).then_some(Recalled {
        server_id,
        client_id,
    })
}

fn content(entry: &Value) -> (MessageKind, String) {
    if number(&entry["isE2EE"]).unwrap_or(0) != 0 {
        return (MessageKind::Unsupported, END_TO_END.into());
    }
    let content = &entry["content"];
    // With a quote or a mention the text moves into `title`.
    match content.as_str().or_else(|| content["title"].as_str()) {
        Some(text) if entry["msgType"] == "webchat" => (MessageKind::Text, text.to_owned()),
        _ => (MessageKind::Unsupported, UNSUPPORTED.into()),
    }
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
