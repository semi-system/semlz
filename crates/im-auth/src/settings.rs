//! What the service keeps about how others see and reach the account, for all of its devices. See
//! `contract/http/auth/setting.me.json`.

use std::collections::BTreeMap;

use im_model::ErrorCode;
use im_transport::{AuthorizedSession, HttpClient, Method, Service};
use serde_json::{Value, json};

/// The names of the service, and what each may be.
const KNOWN: [(&str, &[i64]); 10] = [
    // Whether others learn that a message was seen. Without it, we do not learn it of them either.
    ("display_seen_status", &[0, 1]),
    ("show_online_status", &[0, 1]),
    // Not at all, with the year, or without it.
    ("view_birthday", &[0, 1, 2]),
    // Everybody, or only friends.
    ("receive_message", &[1, 2]),
    // Only friends, everybody, or friends and whoever we have written with.
    ("accept_stranger_call", &[2, 3, 4]),
    // How strangers may find us or ask to be friends.
    ("add_friend_via_phone", &[0, 1]),
    ("add_friend_via_qr", &[0, 1]),
    ("add_friend_via_group", &[0, 1]),
    ("add_friend_via_contact", &[0, 1]),
    ("display_on_recommend_friend", &[0, 1]),
];

/// By the names of the service. What it did not tell is missing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccountSettings(pub BTreeMap<&'static str, i64>);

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
    let read = |(name, _): (&'static str, _)| {
        let value = match &data[name] {
            Value::Bool(is_on) => i64::from(*is_on),
            value => value.as_i64()?,
        };
        Some((name, value))
    };
    let settings: BTreeMap<_, _> = KNOWN.into_iter().filter_map(read).collect();
    if settings.is_empty() {
        return Err(ErrorCode::Rejected);
    }
    Ok(AccountSettings(settings))
}

/// Returns how things are afterwards. Refuses what is not known here.
pub async fn change_setting(
    http: &HttpClient,
    session: &AuthorizedSession,
    name: &str,
    value: i64,
) -> Result<AccountSettings, ErrorCode> {
    let is_known = |(known, values): &(&str, &[i64])| *known == name && values.contains(&value);
    if !KNOWN.iter().any(is_known) {
        return Err(ErrorCode::Rejected);
    }
    let path = "/api/setting/update";
    let body = json!({name: value});
    http.call(session, Service::Account, Method::Get, path, Some(&body))
        .await?;
    fetch_settings(http, session).await
}
