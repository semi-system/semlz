//! What the service keeps about how others see the account, for all of its devices. See
//! `contract/http/auth/setting.me.json`.

use im_model::ErrorCode;
use im_transport::{AuthorizedSession, HttpClient, Method, Service};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccountSettings {
    /// Whether others learn that a message was seen. Without it, we do not learn it of them either.
    pub shows_seen: bool,
}

pub async fn fetch_settings(
    http: &HttpClient,
    session: &AuthorizedSession,
) -> Result<AccountSettings, ErrorCode> {
    let path = "/api/setting/me";
    let data = http
        .call(
            session,
            Service::Account,
            Method::Get,
            path,
            Some(&json!({})),
        )
        .await?;
    let shows_seen = match &data["display_seen_status"] {
        Value::Bool(shows) => *shows,
        value => value.as_i64().ok_or(ErrorCode::Rejected)? != 0,
    };
    Ok(AccountSettings { shows_seen })
}

/// Returns how things are afterwards.
pub async fn set_shows_seen(
    http: &HttpClient,
    session: &AuthorizedSession,
    shows: bool,
) -> Result<AccountSettings, ErrorCode> {
    let body = json!({"display_seen_status": i32::from(shows)});
    let path = "/api/setting/update";
    http.call(session, Service::Account, Method::Get, path, Some(&body))
        .await?;
    fetch_settings(http, session).await
}
