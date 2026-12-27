use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use im_model::{
    Content, ConversationId, ConversationKind, ErrorCode, MessageKind, MessageRow, Quote,
};
use im_transport::{AuthorizedSession, HttpClient, Method, NetError, Service, ServiceError};
use serde_json::{Value, json};

use crate::content::kind_number;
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
    match http
        .call(session, service, Method::Post, path, Some(&body))
        .await
    {
        Ok(data) => SendOutcome::Accepted {
            server_id: id(&data["msgId"]),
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

/// See "Gửi chữ", "Trả lời" in docs/protocol/messages.md and "Nhãn dán" in media.md.
fn request(
    session: &AuthorizedSession,
    message: &Outgoing<'_>,
) -> Option<(Service, &'static str, Value)> {
    let (to, content) = (message.to, message.content);
    let direct = to.kind == ConversationKind::Direct;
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
            match quote {
                None => ["/api/message/sms", "/api/group/sendmsg"],
                Some(quote) => {
                    if !direct {
                        body["language"] = json!("vi");
                    }
                    name_original(&mut body, quote, message.quoted);
                    ["/api/message/quote", "/api/group/quote"]
                }
            }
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
        _ => return None,
    };
    body[if direct { "toid" } else { "grid" }] = json!(to.remote_id);
    Some(if direct {
        (Service::Chat, paths[0], body)
    } else {
        (Service::Group, paths[1], body)
    })
}

fn name_original(body: &mut Value, quote: &Quote, original: Option<&MessageRow>) {
    body["qmsgOwner"] = wire_id(&quote.sender_id);
    body["qmsgId"] = wire_id(&quote.server_id);
    body["qmsgCliId"] = wire_id(&quote.client_id);
    body["qmsgType"] = json!(kind_number(quote.kind));
    body["qmsgTs"] = json!(original.map_or(0, |row| row.ts_ms));
    body["qmsg"] = json!(quote.text);
    // Lets the others show a small picture of what is answered.
    let Some(attachment) = original.and_then(|row| row.attachment.as_ref()) else {
        return;
    };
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
    body["qmsgAttach"] = json!(attach.to_string());
}

/// Ids are sent as numbers where the server compares them as such.
pub(crate) fn wire_id(id: &str) -> Value {
    id.parse::<u64>().map_or_else(|_| json!(id), |n| json!(n))
}
