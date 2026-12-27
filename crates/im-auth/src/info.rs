use std::collections::{BTreeMap, HashMap};

use im_crypto::{RequestCipher, SessionKey, sign};
use im_model::ErrorCode;
use im_transport::{
    AuthorizedSession, Credentials, DeviceIdentity, Endpoints, HttpClient, Service, ServiceError,
    SessionProfile, open_reply,
};
use serde_json::{Value, json};
use url::Url;

use crate::identity::now_ms;

/// Name in the server's list, and the address to use when the list has none we trust.
const SERVICES: [(Service, &str, &str); 7] = [
    (
        Service::Profile,
        "profile",
        "https://tt-profile-wpa.chat.zalo.me",
    ),
    (
        Service::Conversation,
        "conversation",
        "https://tt-convers-wpa.chat.zalo.me",
    ),
    (Service::Chat, "chat", "https://tt-chat3-wpa.chat.zalo.me"),
    (Service::Group, "group", "https://tt-group-wpa.chat.zalo.me"),
    (Service::File, "file", "https://tt-files-wpa.chat.zalo.me"),
    (
        Service::Sticker,
        "sticker",
        "https://tt-sticker-wpa.chat.zalo.me",
    ),
    (
        Service::Reaction,
        "reaction",
        "https://reaction.chat.zalo.me",
    ),
];

pub(crate) fn fallback(service: Service) -> Url {
    let entry = SERVICES.iter().find(|(other, ..)| *other == service);
    let (_, _, url) = entry.expect("every service is listed");
    Url::parse(url).expect("a constant address")
}

/// Asks the server for the session's current addresses and key.
pub async fn refresh(http: &HttpClient, session: &mut AuthorizedSession) -> Result<(), ErrorCode> {
    let mut credentials = session.credentials.clone();
    let info = fetch(
        http,
        &session.endpoints.auth,
        &session.profile,
        &session.identity,
        &mut credentials,
    )
    .await?;
    let auth = session.endpoints.auth.clone();
    let identity = session.identity.clone();
    // Assigned only now, so that a failure leaves the old session as it was.
    *session = authorize(
        http,
        info,
        auth,
        credentials,
        identity,
        session.profile.clone(),
    )?;
    Ok(())
}

pub(crate) async fn fetch(
    http: &HttpClient,
    auth: &Url,
    profile: &SessionProfile,
    identity: &DeviceIdentity,
    credentials: &mut Credentials,
) -> Result<Value, ServiceError> {
    let body = json!({
        "imei": identity.device_id,
        "computer_name": profile.computer_name,
        "language": "vi",
        "ts": now_ms(),
    });
    let path = "api/login/getLoginInfo";
    signed_get(
        http,
        auth,
        path,
        "getlogininfo",
        &body,
        profile,
        identity,
        credentials,
    )
    .await
}

#[allow(clippy::too_many_arguments)] // Bundling them would only move the list elsewhere.
pub(crate) async fn signed_get(
    http: &HttpClient,
    auth: &Url,
    path: &str,
    tag: &str,
    body: &Value,
    profile: &SessionProfile,
    identity: &DeviceIdentity,
    credentials: &mut Credentials,
) -> Result<Value, ServiceError> {
    let (url, cipher) =
        signed_url(auth, path, tag, body, profile, identity).ok_or(ServiceError::Protocol)?;
    let reply = http.get(url, Some(credentials)).await?;
    credentials.absorb(&reply.headers);
    open_reply(&reply, |data| cipher.open(data))
}

/// A request from before the session exists: see "Trước khi đăng nhập" in envelope.md. The
/// server signs everything it receives, so nothing may be added to the address afterwards, except
/// what login.md names.
pub(crate) fn signed_url(
    auth: &Url,
    path: &str,
    tag: &str,
    body: &Value,
    profile: &SessionProfile,
    identity: &DeviceIdentity,
) -> Option<(Url, RequestCipher)> {
    let nonce = RequestCipher::random_nonce();
    let cipher = RequestCipher::new(
        profile.api_type,
        &identity.device_id,
        identity.first_launch_ms,
        &nonce,
    );
    let params = BTreeMap::from([
        ("zcid".to_owned(), cipher.requester().to_owned()),
        ("zcid_ext".to_owned(), nonce),
        ("enc_ver".to_owned(), "v2".to_owned()),
        ("params".to_owned(), cipher.seal(&body.to_string())),
        ("type".to_owned(), profile.api_type.to_string()),
        ("client_version".to_owned(), profile.api_version.to_string()),
    ]);
    let mut url = auth.join(path).ok()?;
    url.query_pairs_mut()
        .extend_pairs(&params)
        .append_pair("signkey", &sign(tag, &params));
    Some((url, cipher))
}

pub(crate) fn authorize(
    http: &HttpClient,
    info: Value,
    auth: Url,
    credentials: Credentials,
    identity: DeviceIdentity,
    profile: SessionProfile,
) -> Result<AuthorizedSession, ErrorCode> {
    let uid = [&info["uid"], &info["userId"]]
        .into_iter()
        .find_map(id_text);
    let key = info["zpw_enk"]
        .as_str()
        .and_then(|key| SessionKey::from_base64(key).ok());
    let trusted = |list: &Value| -> Vec<Url> {
        let urls = list
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str);
        urls.filter_map(|url| Url::parse(url).ok())
            .filter(|url| http.trusts(url))
            .collect()
    };
    let sockets = trusted(&info["zpw_ws"]);
    let (Some(remote_uid), Some(key), false) = (uid, key, sockets.is_empty()) else {
        let fields = info.as_object().map_or(0, serde_json::Map::len);
        log::info!("the session's details are incomplete ({fields} fields)");
        return Err(ErrorCode::Rejected);
    };

    let services = SERVICES.into_iter().map(|(service, name, _)| {
        let mut urls = trusted(&info["zpw_service_map_v3"][name]);
        if urls.is_empty() {
            urls.push(fallback(service));
        }
        (service, urls)
    });
    let name = [&info["display_name"], &info["account"]["display_name"]];
    Ok(AuthorizedSession {
        remote_uid,
        notes_id: id_text(&info["send2me_id"]),
        display_name: name
            .into_iter()
            .find_map(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        key,
        credentials,
        endpoints: Endpoints {
            auth,
            sockets,
            services: services.collect::<HashMap<_, _>>(),
        },
        identity,
        profile,
    })
}

/// Ids arrive as text or as numbers. Zero and nothing are not ids.
fn id_text(value: &Value) -> Option<String> {
    let text = match value {
        Value::String(text) => text.trim().to_owned(),
        Value::Number(number) => number.to_string(),
        _ => return None,
    };
    (!text.is_empty() && text != "0").then_some(text)
}
