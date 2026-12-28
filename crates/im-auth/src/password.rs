use std::fmt;

use im_crypto::{random_salt, seal_password};
use im_model::ErrorCode;
use im_transport::{
    AuthorizedSession, Credentials, DeviceIdentity, HttpClient, ServiceError, SessionProfile,
    open_reply,
};
use serde_json::{Value, json};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;
use url::Url;
use zeroize::Zeroizing;

use crate::LoginState;
use crate::info::{authorize, fetch, signed_fields};
use crate::qr::SESSION_COOKIE;

/// Who signs in with a password. Wiped from memory when dropped, hidden from debug output.
pub struct PhoneLogin {
    phone: Zeroizing<String>,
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

/// One attempt. `states` ends with `Authorized`, `Refused` or `Failed`, unless it was cancelled.
pub async fn login_with_password(
    http: &HttpClient,
    auth: Url,
    profile: SessionProfile,
    identity: DeviceIdentity,
    who: &PhoneLogin,
    states: watch::Sender<LoginState>,
    cancel: CancellationToken,
) -> Result<AuthorizedSession, ErrorCode> {
    let mut credentials = Credentials::default();
    let attempt = async {
        ask(http, &auth, &profile, &identity, who, &mut credentials).await?;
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

/// See docs/protocol/login.md. Leaves the session's cookie in `credentials`.
async fn ask(
    http: &HttpClient,
    auth: &Url,
    profile: &SessionProfile,
    identity: &DeviceIdentity,
    who: &PhoneLogin,
    credentials: &mut Credentials,
) -> Result<(), ServiceError> {
    let salt = random_salt();
    let body = json!({
        "phone_num": &*who.phone,
        "iso_country_code": "VN",
        "password": seal_password(&who.phone, &identity.device_id, &salt, &who.password),
        "salt": salt,
        "cptch_token": "",
        "cptch_answer": "",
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
