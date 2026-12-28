use im_crypto::SessionKey;
use im_model::ErrorCode;
use im_transport::{
    AuthorizedSession, Credentials, DeviceIdentity, HttpClient, ServiceError, SessionProfile,
};
use serde_json::{Value, json};
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;
use url::Url;
use zeroize::Zeroizing;

use crate::info::{fetch, signed_get};
use crate::password::{LETTERS, Letters, finish, read_letters};
use crate::qr::SESSION_COOKIE;
use crate::{LoginState, PhoneLogin};

/// The official client goes on to the code after this one as well.
const HAS_A_CODE: i64 = 18073;
/// A question that only the owner can answer is to be answered first, which is not supported.
const QUESTION_WANTED: i64 = 18036;
/// The permission to set a password is wrong, unknown or too old, so everything has to begin again.
const PERMISSION_OVER: [i64; 3] = [18052, 18053, 18055];
const TIME_ZONE: &str = "+07:00";

/// Sets a new password for somebody who has forgotten the old one, and signs in with it. See docs/protocol/login.md.
/// Of `who`, only the number counts. After `Code` and `NewPassword`, what was typed comes through `answers`.
#[allow(clippy::too_many_arguments)] // Bundling them would only move the list elsewhere.
pub async fn reset_password(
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
        let base = |more: Value| {
            let mut body = json!({
                "imei": identity.device_id, "phone_num": &*who.phone, "iso_code": "VN",
                "computer_name": profile.computer_name, "language": "vi",
            });
            if let (Value::Object(body), Value::Object(more)) = (&mut body, more) {
                body.extend(more);
            }
            body
        };
        let mut letters = Letters::default();
        loop {
            let given = |text: &str| (!text.is_empty()).then(|| text.to_owned());
            let body = base(json!({
                "active_type": 1, "context": 2,
                "cptch_token": given(&letters.token), "cptch_answer": given(&letters.answer),
            }));
            let path = "api/register/verifyPhone";
            let asked = signed_get(
                http,
                &auth,
                path,
                "verifyphone",
                &body,
                &profile,
                &identity,
                &mut credentials,
            );
            let code = match asked.await {
                Err(ServiceError::Refused { code, .. }) if LETTERS.contains(&code) => code,
                Err(ServiceError::Refused {
                    code: HAS_A_CODE, ..
                }) => break,
                asked => {
                    asked?;
                    break;
                }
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

        let mut refused = 0;
        let permission = loop {
            let code = typed(&states, LoginState::Code { refused }, &mut answers).await?;
            let body = base(json!({
                "otp_code": code.trim(), "time_zone": TIME_ZONE, "reset_passw": 1, "active_type": 3,
            }));
            let path = "api/register/validateActiveCode";
            let asked = signed_get(
                http,
                &auth,
                path,
                "validateactivecode",
                &body,
                &profile,
                &identity,
                &mut credentials,
            );
            match asked.await {
                Err(ServiceError::Refused { code, .. }) => refused = code,
                asked => break asked?,
            }
        };
        if permission["requireSEQ"] == 1 {
            return Err(refusal(QUESTION_WANTED));
        }
        let token = permission["token"].as_str().unwrap_or_default();
        let key = permission["enk"].as_str().unwrap_or_default();
        let key = SessionKey::from_base64(key).map_err(|_| ServiceError::Protocol)?;

        let mut refused = 0;
        let answer = loop {
            let password =
                typed(&states, LoginState::NewPassword { refused }, &mut answers).await?;
            let sealed = key.seal(password.trim().as_bytes());
            let body = base(json!({
                "passwd": sealed, "re_passwd": sealed, "time_zone": TIME_ZONE, "resetpwd_token": token,
            }));
            let path = "api/login/loginByResetPwd";
            let asked = signed_get(
                http,
                &auth,
                path,
                "loginbyresetpwd",
                &body,
                &profile,
                &identity,
                &mut credentials,
            );
            match asked.await {
                Err(ServiceError::Refused { code, .. }) if !PERMISSION_OVER.contains(&code) => {
                    refused = code;
                }
                asked => break asked?,
            }
        };
        if let Some(cookie) = answer[SESSION_COOKIE].as_str() {
            credentials.set(SESSION_COOKIE, cookie);
        }
        if !credentials.has(SESSION_COOKIE) {
            log::info!("a new password was set, but there is no session");
            return Err(refusal(QUESTION_WANTED));
        }
        fetch(http, &auth, &profile, &identity, &mut credentials).await
    };
    let info = tokio::select! {
        info = attempt => info,
        () = cancel.cancelled() => return Err(ErrorCode::Rejected),
    };
    finish(http, info, auth, credentials, identity, profile, &states)
}

/// What a person types after this has been shown. Nothing at all does not count.
async fn typed(
    states: &watch::Sender<LoginState>,
    state: LoginState,
    answers: &mut mpsc::UnboundedReceiver<String>,
) -> Result<Zeroizing<String>, ServiceError> {
    states.send_replace(state);
    loop {
        let answer = answers.recv().await.ok_or(ServiceError::Protocol)?;
        let answer = Zeroizing::new(answer);
        if !answer.trim().is_empty() {
            states.send_replace(LoginState::Requesting);
            return Ok(answer);
        }
    }
}

fn refusal(code: i64) -> ServiceError {
    ServiceError::Refused {
        code,
        data: Value::Null,
    }
}
