//! What was sent to a group, as the service keeps it. See `contract/http/media_store/mediastore.list.json`.

use im_model::{Attachment, ErrorCode, MessageKind, MessageRow, MessageState, Reached};
use im_transport::{AuthorizedSession, HttpClient, Method, Service};
use serde_json::{Value, json};
use url::Url;

use crate::parse::{id, number};

/// Files, or links, the latest first. Also tells where the next page begins, unless this is the last one. The rows have
/// negative local ids: nothing is known of them here.
pub async fn shared_in_group(
    http: &HttpClient,
    session: &AuthorizedSession,
    group: &str,
    kind: MessageKind,
    from: Option<&str>,
) -> Result<(Vec<MessageRow>, Option<String>), ErrorCode> {
    let name = match kind {
        MessageKind::File => "file",
        MessageKind::Link => "link",
        _ => return Ok((Vec::new(), None)),
    };
    let mut body = json!({"media_type": name, "group_id": group, "limit": 50, "imei": session.identity.device_id});
    if let Some(from) = from {
        body["last_id"] = json!(from);
    }
    let path = "/api/mediastore/list";
    let data = http
        .call(session, Service::MediaStore, Method::Get, path, Some(&body))
        .await?;
    let list = data["items"].as_array().into_iter().flatten();
    let rows = list.filter_map(|entry| read(http, entry, kind, &session.remote_uid));
    let more = number(&data["has_more"]).is_some_and(|more| more != 0);
    let next = id(&data["last_id"]).filter(|next| more && Some(next.as_str()) != from);
    Ok((rows.collect(), next))
}

fn read(http: &HttpClient, entry: &Value, kind: MessageKind, me: &str) -> Option<MessageRow> {
    let text = |name: &str| entry[name].as_str().unwrap_or_default().to_owned();
    let served = |url: &Url| http.fetches_from(url);
    let url = Url::parse(entry["src_url"].as_str()?).ok()?;
    let is_right = match kind {
        MessageKind::File => served(&url),
        _ => matches!(url.scheme(), "http" | "https"),
    };
    let server_id = id(&entry["global_msg_id"])?;
    let local_id = -server_id.parse::<i64>().ok().filter(|id| *id > 0)?;
    let sender_id = id(&entry["owner_id"])?;
    let mut thumb = text("thumb_url");
    if !Url::parse(&thumb).is_ok_and(|url| served(&url)) {
        thumb.clear();
    }
    let attachment = Attachment {
        url: text("src_url"),
        thumb,
        name: if kind == MessageKind::File {
            text("file_name")
        } else {
            text("title")
        },
        size: number(&entry["file_size"])
            .and_then(|size| u64::try_from(size).ok())
            .unwrap_or(0),
        checksum: text("checksum"),
        ..Attachment::default()
    };
    is_right.then(|| MessageRow {
        local_id,
        server_id: Some(server_id),
        client_id: id(&entry["client_msg_id"]).and_then(|id| id.parse().ok()),
        outgoing: sender_id == me,
        sender_id,
        sender_name: text("owner_name"),
        sender_avatar: String::new(),
        body: if kind == MessageKind::Link {
            attachment.url.clone()
        } else {
            String::new()
        },
        kind,
        attachment: Some(attachment),
        quote: None,
        reactions: Vec::new(),
        ts_ms: number(&entry["created_time"]).unwrap_or(0),
        state: MessageState::Sent,
        recalled: false,
        removed: false,
        reached: Reached::Server,
        seen_by: Vec::new(),
        expires_ms: 0,
        mentions: Vec::new(),
        styles: Vec::new(),
    })
}
