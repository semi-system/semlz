use im_model::ErrorCode;
use im_store::IncomingMessage;
use im_transport::{AuthorizedSession, HttpClient, Method, Service};
use serde_json::json;

use crate::parse_messages;

/// Recent messages across all conversations, to fill the list after signing in.
pub async fn preload(
    http: &HttpClient,
    session: &AuthorizedSession,
) -> Result<Vec<IncomingMessage>, ErrorCode> {
    let body = json!({"threadIdLocalMsgId": "{}", "imei": session.identity.device_id});
    let path = "/api/preloadconvers/get-last-msgs";
    let data = http
        .call(
            session,
            Service::Conversation,
            Method::Get,
            path,
            Some(&body),
        )
        .await?;
    let messages = parse_messages(&data, &session.remote_uid, false);
    log::info!("{} messages in the overview", messages.len());
    Ok(messages)
}

/// The newest messages of a group. The server offers no such thing for one-to-one chats.
pub async fn group_history(
    http: &HttpClient,
    session: &AuthorizedSession,
    group: &str,
    count: u32,
) -> Result<Vec<IncomingMessage>, ErrorCode> {
    let body = json!({"grid": group, "count": count, "imei": session.identity.device_id});
    let path = "/api/group/history";
    let data = http
        .call(session, Service::Group, Method::Get, path, Some(&body))
        .await?;
    Ok(parse_messages(&data, &session.remote_uid, false))
}
