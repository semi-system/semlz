use im_model::{ConversationId, ConversationKind, ErrorCode};
use im_transport::{AuthorizedSession, HttpClient, Method, Service};
use serde_json::json;

use crate::send::wire_id;

/// Takes back one of our own messages for everyone.
pub async fn recall(
    http: &HttpClient,
    session: &AuthorizedSession,
    to: &ConversationId,
    request_id: u64,
    server_id: &str,
    client_id: u64,
    is_sealed: bool,
) -> Result<(), ErrorCode> {
    let mut body =
        json!({"msgId": server_id, "clientId": request_id, "cliMsgIdUndo": client_id.to_string()});
    let (service, path) = match to.kind {
        ConversationKind::Direct if is_sealed => {
            body["toid"] = json!(to.remote_id);
            body["destType"] = json!(3);
            (Service::Sealed, "/api/e2ee/pc/message/undo")
        }
        ConversationKind::Direct => {
            body["toid"] = json!(to.remote_id);
            (Service::Chat, "/api/message/undo")
        }
        ConversationKind::Group => {
            body["grid"] = json!(to.remote_id);
            body["visibility"] = json!(0);
            body["imei"] = json!(session.identity.device_id);
            (Service::Group, "/api/group/undomsg")
        }
    };
    http.call(session, service, Method::Post, path, Some(&body))
        .await?;
    Ok(())
}

/// One of several messages that are taken back together.
pub struct Recalled<'a> {
    /// A new number for the request.
    pub request_id: u64,
    pub server_id: &'a str,
    pub client_id: u64,
}

/// Takes back several of our own messages of one conversation. Says for each whether it is gone.
pub async fn recall_all(
    http: &HttpClient,
    session: &AuthorizedSession,
    to: &ConversationId,
    messages: &[Recalled<'_>],
    is_sealed: bool,
) -> Result<Vec<bool>, ErrorCode> {
    let list = messages.iter().map(|one| {
        json!({
            "cliMsgId": one.request_id, "cliMsgIdUndo": one.client_id, "globalMsgId": wire_id(one.server_id),
        })
    });
    let mut body = json!({"msgs": list.collect::<Vec<_>>()});
    let (service, path) = match to.kind {
        ConversationKind::Direct if is_sealed => {
            body["toid"] = json!(to.remote_id);
            body["destType"] = json!(3);
            (Service::Sealed, "/api/e2ee/pc/message/multi_undo")
        }
        ConversationKind::Direct => {
            body["toid"] = json!(to.remote_id);
            (Service::Chat, "/api/message/multi_undo")
        }
        ConversationKind::Group => {
            body["grid"] = json!(to.remote_id);
            (Service::Group, "/api/group/multi_undomsg")
        }
    };
    let answer = http
        .call(session, service, Method::Post, path, Some(&body))
        .await?;
    // Those that were taken back have the number of the notice behind our own.
    let notices = &answer["data"];
    let gone = |one: &Recalled| !notices[one.request_id.to_string()].is_null();
    Ok(messages.iter().map(gone).collect())
}

/// Removes a message from all of our own devices. Others keep it.
pub async fn hide(
    http: &HttpClient,
    session: &AuthorizedSession,
    to: &ConversationId,
    request_id: u64,
    server_id: &str,
    client_id: u64,
    owner: &str,
) -> Result<(), ErrorCode> {
    let message = json!({
        "cliMsgId": client_id, "globalMsgId": wire_id(server_id), "ownerId": owner, "destId": to.remote_id,
    });
    let mut body = json!({"cliMsgId": request_id, "msgs": [message], "onlyMe": 1});
    let (service, path) = match to.kind {
        ConversationKind::Direct => {
            body["toid"] = json!(to.remote_id);
            body["imei"] = json!(session.identity.device_id);
            (Service::Chat, "/api/message/delete")
        }
        ConversationKind::Group => {
            body["grid"] = json!(to.remote_id);
            (Service::Group, "/api/group/deletemsg")
        }
    };
    http.call(session, service, Method::Post, path, Some(&body))
        .await?;
    Ok(())
}
