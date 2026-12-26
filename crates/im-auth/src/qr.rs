use std::time::Duration;

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use im_model::ErrorCode;
use im_transport::{
    AuthorizedSession, Credentials, DeviceIdentity, HttpClient, NetError, ServiceError,
    SessionProfile,
};
use serde_json::{Value, json};
use tokio::sync::watch;
use tokio::time::{Instant, sleep, timeout_at};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::identity::now_ms;
use crate::info::{authorize, fetch, signed_get};

const POLL_PAUSE: Duration = Duration::from_millis(800);
const DEFAULT_LIFETIME_S: u64 = 180;
pub(crate) const SESSION_COOKIE: &str = "zpw_sek";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoginState {
    Requesting,
    WaitingScan {
        png: Vec<u8>,
        expires_at_ms: i64,
    },
    WaitingConfirm {
        name: String,
    },
    Authorized,
    /// The code ran out or was declined on the phone. A new one can be requested.
    Expired,
    Limited {
        retry_after_s: u32,
    },
    /// The server said no to a phone number and password. Its reasons are not documented.
    Refused {
        code: i64,
    },
    Failed(ErrorCode),
}

/// One attempt, from requesting a code to a usable session. `states` always ends with one of
/// the states from `Authorized` on, unless the attempt was cancelled.
pub async fn login_with_qr(
    http: &HttpClient,
    auth: Url,
    profile: SessionProfile,
    identity: DeviceIdentity,
    states: watch::Sender<LoginState>,
    cancel: CancellationToken,
) -> Result<AuthorizedSession, ErrorCode> {
    let mut attempt = Attempt {
        http,
        auth,
        profile,
        identity,
        credentials: Credentials::default(),
        states: &states,
    };
    let result = tokio::select! {
        result = attempt.run() => result,
        () = cancel.cancelled() => return Err(ErrorCode::Rejected),
    };
    match result {
        Ok(info) => {
            let Attempt {
                auth,
                profile,
                identity,
                credentials,
                ..
            } = attempt;
            let session = authorize(http, info, auth, credentials, identity, profile);
            states.send_replace(match &session {
                Ok(_) => LoginState::Authorized,
                Err(code) => LoginState::Failed(*code),
            });
            session
        }
        Err(end) => {
            let (state, code) = match end {
                End::Declined => (LoginState::Expired, ErrorCode::Rejected),
                End::TimedOut => (LoginState::Expired, ErrorCode::Timeout),
                End::Failed(ServiceError::Refused { code: 18012, data }) => {
                    let left_ms = data["time_left"].as_u64().unwrap_or(45_000);
                    let retry_after_s = u32::try_from(left_ms.div_ceil(1000)).unwrap_or(u32::MAX);
                    (
                        LoginState::Limited { retry_after_s },
                        ErrorCode::RateLimited,
                    )
                }
                End::Failed(error) => {
                    let code = ErrorCode::from(error);
                    (LoginState::Failed(code), code)
                }
            };
            states.send_replace(state);
            Err(code)
        }
    }
}

enum End {
    Declined,
    TimedOut,
    Failed(ServiceError),
}

impl<E: Into<ServiceError>> From<E> for End {
    fn from(error: E) -> Self {
        Self::Failed(error.into())
    }
}

struct Attempt<'a> {
    http: &'a HttpClient,
    auth: Url,
    profile: SessionProfile,
    identity: DeviceIdentity,
    credentials: Credentials,
    states: &'a watch::Sender<LoginState>,
}

struct Code {
    png: Vec<u8>,
    scan: Url,
    confirm: Url,
    lifetime: Duration,
}

enum Poll {
    Pending,
    Scanned(String),
    Confirmed,
    Replaced(Code),
    Declined,
}

impl Attempt<'_> {
    /// Runs until the phone has confirmed, and returns the session's details.
    async fn run(&mut self) -> Result<Value, End> {
        let mut code = self.request_code().await?;
        let mut deadline = self.show(&code);
        let mut scanned = false;
        loop {
            let url = if scanned { &code.confirm } else { &code.scan };
            let answer = timeout_at(deadline, self.poll(url.clone(), scanned));
            match answer.await.map_err(|_| End::TimedOut)? {
                Poll::Pending => sleep(POLL_PAUSE).await,
                Poll::Scanned(name) => {
                    scanned = true;
                    self.states
                        .send_replace(LoginState::WaitingConfirm { name });
                }
                Poll::Confirmed => break,
                Poll::Replaced(new) => {
                    scanned = false;
                    deadline = self.show(&new);
                    code = new;
                }
                Poll::Declined => return Err(End::Declined),
            }
        }
        let info = fetch(
            self.http,
            &self.auth,
            &self.profile,
            &self.identity,
            &mut self.credentials,
        );
        Ok(info.await?)
    }

    async fn request_code(&mut self) -> Result<Code, ServiceError> {
        let body = json!({
            "language": "vi",
            "client_time": now_ms() / 1000,
            "imei": self.identity.device_id,
            "computer_name": self.profile.computer_name,
            "logged_uids": "",
            "self_g": 0,
            "qr_form": 0,
        });
        let path = "api/login/reqqr";
        let data = signed_get(
            self.http,
            &self.auth,
            path,
            "reqqr",
            &body,
            &self.profile,
            &self.identity,
            &mut self.credentials,
        )
        .await?;
        self.read_code(&data).ok_or(ServiceError::Protocol)
    }

    fn read_code(&self, data: &Value) -> Option<Code> {
        let url = |name: &str| {
            let url = Url::parse(data[name].as_str()?).ok()?;
            self.http.trusts(&url).then_some(url)
        };
        let png = BASE64.decode(data["base64_qr"].as_str()?.trim()).ok()?;
        Some(Code {
            scan: url("chk_wait_scan")?,
            confirm: url("chk_wait_cfirm")?,
            lifetime: Duration::from_secs(
                data["qr_timeout"].as_u64().unwrap_or(DEFAULT_LIFETIME_S),
            ),
            png: (!png.is_empty()).then_some(png)?,
        })
    }

    /// Returns the moment at which the code stops working.
    fn show(&self, code: &Code) -> Instant {
        let lifetime_ms = i64::try_from(code.lifetime.as_millis()).unwrap_or(i64::MAX);
        self.states.send_replace(LoginState::WaitingScan {
            png: code.png.clone(),
            expires_at_ms: now_ms().saturating_add(lifetime_ms),
        });
        Instant::now() + code.lifetime
    }

    /// See the table in docs/protocol/login.md.
    async fn poll(&mut self, url: Url, scanned: bool) -> Poll {
        let reply = match self.http.get(url, Some(&self.credentials)).await {
            Ok(reply) => reply,
            // The server may hold the request for long, and a short outage is no reason to
            // start over. The code's lifetime bounds the waiting.
            Err(NetError::NoReply | NetError::Offline) => return Poll::Pending,
            Err(_) => return Poll::Declined,
        };
        self.credentials.absorb(&reply.headers);
        if matches!(reply.status, 408 | 500..) {
            return Poll::Pending;
        }
        let answer: Value = serde_json::from_slice(&reply.body).unwrap_or_default();
        let data = &answer["data"];
        let code = answer["error_code"].as_i64();
        log::info!("the code was answered with {code:?}");
        let rotated = data["ntk"].is_string() && data["chk_wait_scan"].is_string();
        if code == Some(-20) || rotated {
            // Without a new image there is nothing to show, so the person has to ask again.
            return self.read_code(data).map_or(Poll::Declined, Poll::Replaced);
        }
        match code {
            Some(0) if self.credentials.has(SESSION_COOKIE) => Poll::Confirmed,
            Some(0) if !scanned && data.is_object() => {
                Poll::Scanned(data["display_name"].as_str().unwrap_or_default().to_owned())
            }
            Some(0 | 18012) => Poll::Pending,
            _ => Poll::Declined,
        }
    }
}
