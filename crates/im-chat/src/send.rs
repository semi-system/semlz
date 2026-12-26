use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use im_model::{ConversationId, ConversationKind, ErrorCode};
use im_transport::{AuthorizedSession, HttpClient, Method, NetError, Service, ServiceError};
use serde_json::json;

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

/// Sends once. `client_id` comes back in the server's copy of the message.
pub async fn send_text(
    http: &HttpClient,
    session: &AuthorizedSession,
    to: &ConversationId,
    client_id: u64,
    text: &str,
) -> SendOutcome {
    if text.trim().is_empty() {
        return SendOutcome::Rejected(ErrorCode::Rejected);
    }
    let device = &session.identity.device_id;
    let (service, path, body) = match to.kind {
        ConversationKind::Direct => (
            Service::Chat,
            "/api/message/sms",
            json!({"toid": to.remote_id, "message": text, "clientId": client_id, "imei": device, "ttl": 0}),
        ),
        ConversationKind::Group => (
            Service::Group,
            "/api/group/sendmsg",
            json!({"grid": to.remote_id, "message": text, "clientId": client_id, "imei": device, "visibility": 0}),
        ),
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
