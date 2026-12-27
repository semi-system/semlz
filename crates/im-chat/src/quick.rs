//! Texts that the user has prepared. The service keeps them for all devices. See
//! `contract/http/quick_message`.

use im_model::{ErrorCode, QuickMessage};
use im_transport::{AuthorizedSession, HttpClient, Method, Service};
use serde_json::{Value, json};

use crate::parse::number;

const LONGEST_KEYWORD: usize = 20;

/// Those with a picture are left out, because only words can be put into what is being written.
pub async fn quick_messages(
    http: &HttpClient,
    session: &AuthorizedSession,
) -> Result<Vec<QuickMessage>, ErrorCode> {
    let body = json!({"version": 0, "lang": 0, "imei": session.identity.device_id});
    let path = "/api/quickmessage/list";
    let data = http
        .call(session, Service::Quick, Method::Get, path, Some(&body))
        .await?;
    let list = data["items"].as_array().into_iter().flatten();
    Ok(list.filter_map(read).collect())
}

fn read(entry: &Value) -> Option<QuickMessage> {
    let text = entry["message"]["title"].as_str()?.to_owned();
    let is_plain = number(&entry["type"]).unwrap_or(0) == 0 && !text.trim().is_empty();
    is_plain.then_some(QuickMessage {
        id: number(&entry["id"])?,
        keyword: entry["keyword"].as_str().unwrap_or_default().to_owned(),
        text,
    })
}

/// Makes a new one, or changes the one with that id. The service only has room for a few.
pub async fn save_quick_message(
    http: &HttpClient,
    session: &AuthorizedSession,
    message: &QuickMessage,
) -> Result<(), ErrorCode> {
    let (keyword, text) = (message.keyword.trim(), message.text.trim());
    let is_word = (1..=LONGEST_KEYWORD).contains(&keyword.chars().count())
        && !keyword.contains(char::is_whitespace);
    if !is_word || text.is_empty() {
        return Err(ErrorCode::Rejected);
    }
    let mut body = json!({"keyword": keyword, "message": {"title": text, "params": ""}, "type": 0});
    let path = if message.id == 0 {
        body["imei"] = json!(session.identity.device_id);
        "/api/quickmessage/create"
    } else {
        body["itemId"] = json!(message.id);
        "/api/quickmessage/update"
    };
    http.call(session, Service::Quick, Method::Get, path, Some(&body))
        .await?;
    Ok(())
}

pub async fn remove_quick_message(
    http: &HttpClient,
    session: &AuthorizedSession,
    id: i64,
) -> Result<(), ErrorCode> {
    let body = json!({"itemIds": [id]});
    let path = "/api/quickmessage/delete";
    http.call(session, Service::Quick, Method::Get, path, Some(&body))
        .await?;
    Ok(())
}
