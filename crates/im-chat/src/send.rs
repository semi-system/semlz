use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use im_crypto::attached::take_apart;
use im_model::{
    Attachment, Content, ConversationId, ConversationKind, ErrorCode, MessageKind, MessageRow,
    Quote, Upload,
};
use im_transport::{AuthorizedSession, HttpClient, Method, NetError, Service, ServiceError};
use serde_json::{Value, json};

use crate::content::{EVERYONE, kind_number};
use crate::links::site;
use crate::parse::id;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SendOutcome {
    Accepted {
        server_id: Option<String>,
    },
    /// Certainly not sent.
    Rejected(ErrorCode),
    /// It may or may not have been sent. Sending again could deliver it twice.
    Uncertain,
}

/// A message on its way out.
pub struct Outgoing<'a> {
    pub to: &'a ConversationId,
    /// Comes back in the server's copy of the message.
    pub client_id: u64,
    pub content: &'a Content,
    /// The message named by the quote, if it is still here.
    pub quoted: Option<&'a MessageRow>,
    /// Where the server put the picture or file that belongs to it.
    pub upload: Option<&'a Upload>,
    /// After so many ms it goes away by itself, for everyone. 0 if it stays.
    pub lifetime_ms: i64,
}

/// Sends once. Files have to be uploaded first.
pub async fn send(
    http: &HttpClient,
    session: &AuthorizedSession,
    message: &Outgoing<'_>,
) -> SendOutcome {
    let Some((service, path, body)) = request(session, message) else {
        return SendOutcome::Rejected(ErrorCode::Rejected);
    };
    let sent = http.call(session, service, Method::Post, path, Some(&body));
    SendOutcome::of(sent.await)
}

impl SendOutcome {
    pub(crate) fn of(answer: Result<Value, ServiceError>) -> Self {
        match answer {
            Ok(data) => SendOutcome::Accepted {
                // Encrypted conversations have another name for it.
                server_id: id(&data["msgId"]).or_else(|| id(&data["minGlobalMsgId"])),
            },
            // The request arrived, but the answer was lost, unreadable, or came from a gateway.
            Err(
                ServiceError::Net(NetError::NoReply | NetError::TooLarge)
                | ServiceError::Http(500..)
                | ServiceError::Protocol,
            ) => SendOutcome::Uncertain,
            Err(error) => SendOutcome::Rejected(error.into()),
        }
    }
}

/// Numbers for outgoing messages: the current time, but never the same or a smaller one twice.
#[derive(Debug, Default)]
pub struct ClientIds(AtomicU64);

impl ClientIds {
    pub fn next(&self) -> u64 {
        let elapsed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let now = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
        let after = |last: u64| now.max(last + 1);
        let last = self
            .0
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |last| {
                Some(after(last))
            });
        after(last.unwrap_or_else(|last| last))
    }
}

/// See "Sending text", "Replying" in docs/protocol/messages.md and "Stickers" in media.md.
fn request(
    session: &AuthorizedSession,
    message: &Outgoing<'_>,
) -> Option<(Service, &'static str, Value)> {
    let (to, content) = (message.to, message.content);
    let file = content.attachment.as_ref();
    if file.is_some_and(|file| {
        [&file.url, &file.thumb]
            .into_iter()
            .any(|url| take_apart(url).is_some())
    }) {
        return None; // Its key is only for two people.
    }
    let direct = to.kind == ConversationKind::Direct;
    let served = message.upload.cloned().or_else(|| at_the_server(message));
    let upload = served.as_ref();
    let mut body = json!({"clientId": message.client_id, "imei": session.identity.device_id});
    let paths = match (content.kind, &content.quote) {
        (MessageKind::Text, _) if content.body.trim().is_empty() => return None,
        (MessageKind::Text, quote) => {
            body["message"] = json!(content.body);
            if direct {
                body["ttl"] = json!(0);
            } else {
                body["visibility"] = json!(0);
            }
            if !direct && !content.mentions.is_empty() {
                body["mentionInfo"] = json!(mentions(content));
            }
            if let Some(looks) = looks(content) {
                body["textProperties"] = json!(looks);
            }
            match quote {
                None if content.mentions.is_empty() || direct => {
                    ["/api/message/sms", "/api/group/sendmsg"]
                }
                None => {
                    body["language"] = json!("vi");
                    body["ttl"] = json!(0);
                    ["/api/message/sms", "/api/group/mention"]
                }
                Some(quote) => {
                    if !direct {
                        body["language"] = json!("vi");
                    }
                    name_original(&mut body, quote, message.quoted);
                    ["/api/message/quote", "/api/group/quote"]
                }
            }
        }
        (MessageKind::Link, _) => {
            let page = content.attachment.as_ref()?;
            let fields = json!({
                "msg": content.body, "href": page.url, "src": site(&page.url), "title": page.name, "desc": "",
                "thumb": page.thumb, "type": 0, "media": "{}", "language": "vi", "ttl": 0,
            });
            add(&mut body, fields);
            if direct {
                body["toId"] = json!(to.remote_id);
                body["mentionInfo"] = json!("");
            } else {
                body["mentionInfo"] = json!(mentions(content));
            }
            ["/api/message/link", "/api/group/sendlink"]
        }
        (MessageKind::Gif, _) => {
            let gif = content.attachment.as_ref()?;
            let fields = json!({
                "clientId": message.client_id.to_string(), "href": gif.url, "thumb": gif.thumb, "width": gif.width,
                "height": gif.height, "msg": "", "type": 0, "ttl": 0,
            });
            add(&mut body, fields);
            if !direct {
                body["visibility"] = json!(0);
            }
            ["/api/message/gif", "/api/group/gif"]
        }
        (MessageKind::Sticker, _) => {
            let sticker = content.attachment.as_ref()?.sticker?;
            body["stickerId"] = json!(sticker.id);
            body["cateId"] = json!(sticker.category);
            body["type"] = json!(sticker.style);
            body["ttl"] = json!(0);
            body["zsource"] = json!(-1);
            ["/api/message/sticker", "/api/group/sticker"]
        }
        (MessageKind::Photo, _) => {
            let photo = content.attachment.as_ref()?;
            add_photo(
                &mut body,
                message.client_id,
                content,
                photo,
                upload?,
                direct,
            );
            [
                "/api/message/photo_original/send",
                "/api/group/photo_original/send",
            ]
        }
        (MessageKind::File, _) => {
            add_file(
                &mut body,
                message.client_id,
                content.attachment.as_ref()?,
                upload?,
            );
            ["/api/message/asyncfile/msg", "/api/group/asyncfile/msg"]
        }
        (MessageKind::Voice | MessageKind::Video | MessageKind::Contact, _) => {
            let fields = pass_on(content, content.attachment.as_ref()?, upload?);
            add(&mut body, fields);
            body["clientId"] = json!(message.client_id.to_string());
            if direct {
                // Only this address spells it like that.
                body["toId"] = json!(to.remote_id);
            } else {
                body["visibility"] = json!(0);
            }
            ["/api/message/forward", "/api/group/forward"]
        }
        _ => return None,
    };
    if message.lifetime_ms > 0 || body.get("ttl").is_some() {
        body["ttl"] = json!(message.lifetime_ms);
    }
    if body.get("toId").is_none() {
        body[if direct { "toid" } else { "grid" }] = json!(to.remote_id);
    }
    let service = match (upload, direct) {
        (Some(_), _) => Service::File,
        _ if content.kind == MessageKind::Gif => Service::File,
        (None, true) => Service::Chat,
        (None, false) => Service::Group,
    };
    Some((service, paths[usize::from(!direct)], body))
}

/// How parts of the text look, as text.
pub(crate) fn looks(content: &Content) -> Option<String> {
    let list = content
        .styles
        .iter()
        .map(|style| json!({"start": style.start, "len": style.length, "st": style.look}));
    let properties = json!({"styles": Value::from_iter(list), "ver": 0});
    (!content.styles.is_empty()).then(|| properties.to_string())
}

fn mentions(content: &Content) -> String {
    let list = content.mentions.iter().map(|mention| {
        let everyone = mention.user_id.is_empty();
        let user = if everyone { EVERYONE } else { &mention.user_id };
        json!({"pos": mention.start, "uid": user, "len": mention.length, "type": u8::from(everyone)})
    });
    Value::from_iter(list).to_string()
}

/// See "Uploading" in docs/protocol/media.md.
fn add_photo(
    body: &mut Value,
    client_id: u64,
    content: &Content,
    photo: &Attachment,
    upload: &Upload,
    direct: bool,
) {
    let together = photo.album_count > 1;
    let fields = json!({
        "clientId": client_id.to_string(), "photoId": wire_id(&upload.id), "width": photo.width, "height": photo.height,
        "rawUrl": upload.url, "hdUrl": upload.best, "thumbUrl": upload.thumb, "hdSize": photo.size.to_string(),
        // Words that belong to several pictures are a message of their own.
        "desc": if together { "" } else { &content.body },
        "zsource": -1, "ttl": 0, "jcp": "{\"convertible\":\"jxl\"}",
    });
    add(body, fields);
    body[if direct { "normalUrl" } else { "oriUrl" }] = json!(upload.url);
    if together {
        let group = json!({"groupMediaMsg": {"groupLayoutId": photo.album}});
        let fields = json!({
            "groupLayoutId": photo.album, "isGroupLayout": 1, "idInGroup": photo.album_place,
            "totalItemInGroup": photo.album_count, "extMsgProp": group.to_string(),
        });
        add(body, fields);
    }
}

fn add_file(body: &mut Value, client_id: u64, file: &Attachment, upload: &Upload) {
    let ending = file.name.rsplit_once('.').map_or("", |(_, ending)| ending);
    let ending = ending.to_lowercase();
    let fields = json!({
        "clientId": upload.client_id.unwrap_or(client_id), "fileId": upload.id, "checksum": upload.checksum,
        "checksumSha": "", "extention": ending, "fileExt": ending, "totalSize": file.size,
        "fileSize": file.size.to_string(), "fileName": file.name, "fType": 1, "fileCount": 0, "fdata": "{}",
        "fileUrl": upload.url, "zsource": -1, "ttl": 0,
    });
    add(body, fields);
}

/// See `contract/http/file/message.forward.json`.
fn pass_on(content: &Content, attachment: &Attachment, upload: &Upload) -> Value {
    let (number, info) = match content.kind {
        MessageKind::Contact => (6, json!({"contactUid": upload.id, "qrCodeUrl": upload.url})),
        MessageKind::Video => (
            5,
            json!({
                "videoUrl": upload.url, "thumbUrl": upload.thumb, "duration": attachment.duration_ms,
                "width": attachment.width, "height": attachment.height, "fileSize": attachment.size,
                "title": content.body,
                "properties": {"color": -1, "size": -1, "type": 1003, "subType": 0,
                    "ext": {"sSrcType": -1, "sSrcStr": "", "msg_warning_type": 0}},
            }),
        ),
        _ => (
            3,
            json!({
                "voiceUrl": upload.url, "m4aUrl": upload.best, "fileSize": attachment.size,
                "duration": attachment.duration_ms,
            }),
        ),
    };
    json!({"msgType": number, "msgInfo": info.to_string(), "zsource": -1, "ttl": 0})
}

/// What somebody else has uploaded, or we have before, does not have to be uploaded again.
pub(crate) fn at_the_server(message: &Outgoing<'_>) -> Option<Upload> {
    let file = message.content.attachment.as_ref()?;
    let id = match message.content.kind {
        MessageKind::Photo | MessageKind::Voice | MessageKind::Video => message.client_id,
        // The server refuses it without.
        MessageKind::File if !file.checksum.is_empty() => message.client_id,
        _ => return None,
    };
    if !file.url.starts_with("http") {
        return None;
    }
    let small = if file.thumb.is_empty() {
        &file.url
    } else {
        &file.thumb
    };
    let is_photo = message.content.kind == MessageKind::Photo;
    Some(Upload {
        id: id.to_string(),
        client_id: None,
        url: if is_photo { small } else { &file.url }.clone(),
        best: file.url.clone(),
        thumb: small.clone(),
        checksum: file.checksum.clone(),
    })
}

pub(crate) fn add(body: &mut Value, fields: Value) {
    if let (Value::Object(body), Value::Object(fields)) = (body, fields) {
        body.extend(fields);
    }
}

fn name_original(body: &mut Value, quote: &Quote, original: Option<&MessageRow>) {
    body["qmsgOwner"] = wire_id(&quote.sender_id);
    body["qmsgId"] = wire_id(&quote.server_id);
    body["qmsgCliId"] = wire_id(&quote.client_id);
    body["qmsgType"] = json!(kind_number(quote.kind));
    body["qmsgTs"] = json!(original.map_or(0, |row| row.ts_ms));
    body["qmsg"] = json!(quote.text);
    if let Some(attach) = small_picture(quote, original) {
        body["qmsgAttach"] = json!(attach);
    }
}

/// Lets the others show a small picture of what is answered.
pub(crate) fn small_picture(quote: &Quote, original: Option<&MessageRow>) -> Option<String> {
    let attachment = original?.attachment.as_ref()?;
    let attach = match attachment.sticker {
        Some(sticker) => {
            json!({"id": sticker.id, "catId": sticker.category, "type": sticker.style})
        }
        None => {
            let params = json!({"width": attachment.width, "height": attachment.height, "fileSize": attachment.size});
            json!({
                "title": quote.text, "description": "", "href": attachment.url, "thumb": attachment.thumb,
                "params": params.to_string(),
            })
        }
    };
    Some(attach.to_string())
}

/// Ids are sent as numbers where the server compares them as such.
pub(crate) fn wire_id(id: &str) -> Value {
    id.parse::<u64>().map_or_else(|_| json!(id), |n| json!(n))
}
