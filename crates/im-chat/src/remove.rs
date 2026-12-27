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
) -> Result<(), ErrorCode> {
    let mut body =
        json!({"msgId": server_id, "clientId": request_id, "cliMsgIdUndo": client_id.to_string()});
    let (service, path) = match to.kind {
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
