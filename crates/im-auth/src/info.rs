use std::collections::{BTreeMap, HashMap};

use im_crypto::{RequestCipher, SessionKey, sign};
use im_model::ErrorCode;
use im_transport::{
    AuthorizedSession, Credentials, DeviceIdentity, Endpoints, HttpClient, Service, ServiceError,
    SessionProfile, note, open_reply,
};
use serde_json::{Value, json};
use url::Url;

use crate::identity::now_ms;

/// The address to use when the server's list has none we trust.
pub(crate) fn fallback(service: Service) -> Url {
    match service {
        Service::Numbers => {
            return Url::parse("https://zwid.api.zalo.me").expect("a constant address");
        }
        Service::Backup => {
            return Url::parse("https://bkpc2mb.zaloapp.com").expect("a constant address");
        }
        _ => {}
    }
    let host = match service {
        Service::Profile => "tt-profile-wpa",
        Service::Conversation => "tt-convers-wpa",
        Service::Chat => "tt-chat3-wpa",
        Service::Group => "tt-group-wpa",
        Service::File => "tt-files-wpa",
        Service::Sticker => "tt-sticker-wpa",
        Service::Reaction => "reaction",
        Service::Label => "tt-label-wpa",
        Service::Board => "groupboard-wpa",
        Service::FriendBoard => "friendboard-wpa",
        Service::Friend => "tt-friend-wpa",
        Service::Call => "voicecall-wpa",
        Service::MediaStore => "media-wpa",
        // There is no usual address of the others. This one says that it does not know them.
        Service::Account
        | Service::Ai
        | Service::Alias
        | Service::Quick
        | Service::Numbers
        | Service::Backup
        | Service::Sealed => "wpa",
    };
    Url::parse(&format!("https://{host}.chat.zalo.me")).expect("a constant address")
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
    let result = open_reply(&reply, |data| cipher.open(data));
    let request = || json!({"service": "auth", "method": "GET", "path": path, "params": body});
    note(path, request, &result);
    result
}

/// A request from before the session exists: see "Before signing in" in envelope.md. The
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
    let (fields, cipher) = signed_fields(tag, body, profile, identity);
    let mut url = auth.join(path).ok()?;
    url.query_pairs_mut().extend_pairs(&fields);
    Some((url, cipher))
}

/// The same for a request that has them in its body.
pub(crate) fn signed_fields(
    tag: &str,
    body: &Value,
    profile: &SessionProfile,
    identity: &DeviceIdentity,
) -> (Vec<(String, String)>, RequestCipher) {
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
    let signature = sign(tag, &params);
    let mut fields: Vec<_> = params.into_iter().collect();
    fields.push(("signkey".to_owned(), signature));
    (fields, cipher)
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

    let services = Service::ALL.into_iter().map(|service| {
        let mut urls = trusted(&info["zpw_service_map_v3"][service.name()]);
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
