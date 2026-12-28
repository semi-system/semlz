use std::fmt;

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use im_crypto::{random_salt, seal_password};
use im_model::ErrorCode;
use im_transport::{
    AuthorizedSession, Credentials, DeviceIdentity, HttpClient, ServiceError, SessionProfile,
    open_reply,
};
use serde_json::{Value, json};
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;
use url::Url;
use zeroize::Zeroizing;

use crate::LoginState;
use crate::info::{authorize, fetch, signed_fields, signed_get};
use crate::qr::SESSION_COOKIE;

/// Who signs in with a password. Wiped from memory when dropped, hidden from debug output.
pub struct PhoneLogin {
    pub(crate) phone: Zeroizing<String>,
    password: Zeroizing<String>,
}

impl PhoneLogin {
    /// Vietnamese numbers may be written in any of the usual ways.
    pub fn new(phone: &str, password: String) -> Self {
        let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
        let local = match digits.strip_prefix("84") {
            Some(rest) if rest.len() >= 9 => rest,
            _ => digits.strip_prefix('0').unwrap_or(&digits),
        };
        Self {
            phone: Zeroizing::new(format!("0{local}")),
            password: Zeroizing::new(password),
        }
    }
}

impl fmt::Debug for PhoneLogin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PhoneLogin(..)")
    }
}

/// The server wants letters, the ones it got are wrong, or too old.
const LETTERS_WANTED: i64 = 18029;
const LETTERS_WRONG: i64 = 18023;
const LETTERS_OLD: i64 = 18027;

pub(crate) const LETTERS: [i64; 3] = [LETTERS_WANTED, LETTERS_WRONG, LETTERS_OLD];

/// The letters in a picture, and which picture that was.
#[derive(Default)]
pub(crate) struct Letters {
    pub(crate) token: String,
    pub(crate) answer: String,
}

/// One attempt. What a person has read in a picture comes through `answers`, and nothing if they want another picture.
/// `states` ends with `Authorized`, `Refused` or `Failed`, unless it was cancelled.
#[allow(clippy::too_many_arguments)] // Bundling them would only move the list elsewhere.
pub async fn login_with_password(
    http: &HttpClient,
    auth: Url,
    profile: SessionProfile,
    identity: DeviceIdentity,
    who: &PhoneLogin,
    states: watch::Sender<LoginState>,
    mut answers: mpsc::UnboundedReceiver<String>,
    cancel: CancellationToken,
) -> Result<AuthorizedSession, ErrorCode> {
    let mut credentials = Credentials::default();
    let attempt = async {
        let mut letters = Letters::default();
        loop {
            let asked = ask(
                http,
                &auth,
                &profile,
                &identity,
                who,
                &letters,
                &mut credentials,
            );
            let code = match asked.await {
                Err(ServiceError::Refused { code, .. }) if LETTERS.contains(&code) => code,
                asked => break asked?,
            };
            letters = read_letters(
                http,
                &auth,
                &profile,
                &identity,
                &mut credentials,
                &states,
                &mut answers,
                code,
            )
            .await?;
        }
        if !credentials.has(SESSION_COOKIE) {
            // Accepted, but without a session: something more is wanted that we do not know.
            log::info!("accepted without a session");
            return Err(ServiceError::Refused {
                code: 0,
                data: Value::Null,
            });
        }
        fetch(http, &auth, &profile, &identity, &mut credentials).await
    };
    let info = tokio::select! {
        info = attempt => info,
        () = cancel.cancelled() => return Err(ErrorCode::Rejected),
    };
    finish(http, info, auth, credentials, identity, profile, &states)
}

/// Tells how an attempt has ended. `info` are the details of the session.
pub(crate) fn finish(
    http: &HttpClient,
    info: Result<Value, ServiceError>,
    auth: Url,
    credentials: Credentials,
    identity: DeviceIdentity,
    profile: SessionProfile,
    states: &watch::Sender<LoginState>,
) -> Result<AuthorizedSession, ErrorCode> {
    let (state, result) = match info {
        Ok(info) => match authorize(http, info, auth, credentials, identity, profile) {
            Ok(session) => (LoginState::Authorized, Ok(session)),
            Err(code) => (LoginState::Failed(code), Err(code)),
        },
        Err(ServiceError::Refused { code, .. }) => {
            (LoginState::Refused { code }, Err(ErrorCode::Rejected))
        }
        Err(error) => {
            let code = ErrorCode::from(error);
            (LoginState::Failed(code), Err(code))
        }
    };
    states.send_replace(state);
    result
}

/// Shows pictures until somebody has read one. `code` is why the service wants that.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn read_letters(
    http: &HttpClient,
    auth: &Url,
    profile: &SessionProfile,
    identity: &DeviceIdentity,
    credentials: &mut Credentials,
    states: &watch::Sender<LoginState>,
    answers: &mut mpsc::UnboundedReceiver<String>,
    code: i64,
) -> Result<Letters, ServiceError> {
    let mut again = code == LETTERS_WRONG;
    loop {
        let (picture, token, seconds) = picture(http, auth, profile, identity, credentials).await?;
        states.send_replace(LoginState::Letters {
            picture,
            expires_at_ms: now_ms() + seconds * 1000,
            again,
        });
        let answer = answers.recv().await.ok_or(ServiceError::Protocol)?;
        let answer = answer.trim().to_owned();
        if !answer.is_empty() {
            states.send_replace(LoginState::Requesting);
            return Ok(Letters { token, answer });
        }
        again = false;
    }
}

fn now_ms() -> i64 {
    let now = std::time::UNIX_EPOCH.elapsed().unwrap_or_default();
    i64::try_from(now.as_millis()).unwrap_or(i64::MAX)
}

/// One with letters, what it is known by, and for how many seconds it is good.
async fn picture(
    http: &HttpClient,
    auth: &Url,
    profile: &SessionProfile,
    identity: &DeviceIdentity,
    credentials: &mut Credentials,
) -> Result<(Vec<u8>, String, i64), ServiceError> {
    let body = json!({
        "client_time": now_ms() / 1000, "imei": identity.device_id, "computer_name": profile.computer_name,
    });
    let path = "api/login/getCaptcha";
    let data = signed_get(
        http,
        auth,
        path,
        "getcaptcha",
        &body,
        profile,
        identity,
        credentials,
    )
    .await?;
    let picture = BASE64.decode(data["captcha_img"].as_str().unwrap_or_default());
    let picture = picture.map_err(|_| ServiceError::Protocol)?;
    let token = data["token"].as_str().unwrap_or_default().to_owned();
    if picture.is_empty() || token.is_empty() {
        return Err(ServiceError::Protocol);
    }
    let seconds = data["expiration_time"].as_i64().unwrap_or(60);
    Ok((picture, token, seconds.clamp(10, 3600)))
}

/// See docs/protocol/login.md. Leaves the session's cookie in `credentials`.
async fn ask(
    http: &HttpClient,
    auth: &Url,
    profile: &SessionProfile,
    identity: &DeviceIdentity,
    who: &PhoneLogin,
    letters: &Letters,
    credentials: &mut Credentials,
) -> Result<(), ServiceError> {
    let salt = random_salt();
    let body = json!({
        "phone_num": &*who.phone,
        "iso_country_code": "VN",
        "password": seal_password(&who.phone, &identity.device_id, &salt, &who.password),
        "salt": salt,
        "cptch_token": letters.token,
        "cptch_answer": letters.answer,
        "make_answer": 0,
        "language": "vi",
        "logged_uids": null,
        "computer_name": profile.computer_name,
        "imei": identity.device_id,
    });
    let path = "api/login/loginByPasswv2";
    let url = auth.join(path).map_err(|_| ServiceError::Protocol)?;
    let (fields, cipher) = signed_fields("loginbypasswv2", &body, profile, identity);
    let fields: Vec<_> = fields.iter().map(|(k, v)| (&**k, &**v)).collect();
    // In the body, or the service finds the signature wrong.
    let reply = http.post_form(url, &fields, None).await?;
    credentials.absorb(&reply.headers);
    let data = open_reply(&reply, |data| cipher.open(data))?;
    if let Some(cookie) = data[SESSION_COOKIE].as_str() {
        credentials.set(SESSION_COOKIE, cookie);
    }
    Ok(())
}
