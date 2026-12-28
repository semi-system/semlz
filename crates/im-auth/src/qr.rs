use std::time::Duration;

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use im_model::ErrorCode;
use im_transport::{
    AuthorizedSession, Credentials, DeviceIdentity, HttpClient, NetError, ServiceError,
    SessionProfile,
};
use serde_json::{Value, json};
use tokio::sync::watch;
use tokio::time::{Instant, sleep, timeout, timeout_at};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::identity::now_ms;
use crate::info::{authorize, fetch, signed_get};
use crate::picture::sign_in_code;

const POLL_PAUSE: Duration = Duration::from_millis(800);
const SETTLE_PAUSE: Duration = Duration::from_millis(450);
const DEFAULT_LIFETIME_S: u64 = 180;
/// How often a code is renewed for someone who does not scan.
const MAX_RENEWALS: u32 = 5;
const RENEWAL_PAUSE: Duration = Duration::from_secs(2);
/// So many answers in a row that nobody can be waiting for this code any more.
const DEAD_AFTER: u32 = 3;
/// The server may need a moment before it knows a session that was just confirmed.
const NOT_YET: i64 = 102;
/// The service's name for the token of a code that replaces the one just scanned.
const NEXT_TOKEN: &str = "ntk";
pub(crate) const SESSION_COOKIE: &str = "zpw_sek";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoginState {
    Requesting,
    WaitingScan {
        png: Vec<u8>,
        expires_at_ms: i64,
        /// The code has changed, perhaps after a scan, so this one has to be scanned as well.
        again: bool,
    },
    /// Who has scanned the code. `picture` is empty until it is there, which may be never.
    WaitingConfirm {
        name: String,
        picture: Vec<u8>,
    },
    /// Before it goes on, the server wants a person to read the letters in this picture.
    Letters {
        picture: Vec<u8>,
        expires_at_ms: i64,
        /// Those of the last picture were not right.
        again: bool,
    },
    /// For a new password, the owner of the number has to send a message to the service and to type the code that comes
    /// back. `refused` is why the service did not take the last one, or 0.
    Code {
        refused: i64,
    },
    /// The new password is to be chosen. `refused` as in `Code`.
    NewPassword {
        refused: i64,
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

const LARGEST_PICTURE: usize = 2 << 20;
const PICTURE_PATIENCE: Duration = Duration::from_secs(4);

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
                End::Failed(ServiceError::Refused { code, .. }) if code != 600 && code != -102 => {
                    (LoginState::Refused { code }, ErrorCode::Rejected)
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
    /// The name, and the address of a picture or nothing.
    Scanned(String, String),
    Confirmed,
    Replaced(Code),
    /// The code no longer works, and what replaces it is not known.
    Outdated,
    /// Nobody has scanned the code, or it is dead. The server says the same to both.
    NotWaiting,
    Declined,
}

impl Attempt<'_> {
    /// Runs until the phone has confirmed, and returns the session's details.
    async fn run(&mut self) -> Result<Value, End> {
        let mut code = self.request_code().await?;
        let mut deadline = self.show(&code, false);
        let mut scanned = false;
        let mut renewals = 0;
        let mut unanswered = 0;
        loop {
            let url = if scanned { &code.confirm } else { &code.scan };
            let answer = timeout_at(deadline, self.poll(url.clone(), scanned));
            let answer = answer.await.map_err(|_| End::TimedOut)?;
            let answer = match answer {
                Poll::NotWaiting if unanswered + 1 >= DEAD_AFTER => Poll::Outdated,
                Poll::NotWaiting => {
                    unanswered += 1;
                    Poll::Pending
                }
                answer => {
                    unanswered = 0;
                    answer
                }
            };
            match answer {
                Poll::Pending => sleep(POLL_PAUSE).await,
                Poll::Scanned(name, avatar) => {
                    scanned = true;
                    self.states.send_replace(LoginState::WaitingConfirm {
                        name: name.clone(),
                        picture: Vec::new(),
                    });
                    // The answer of the phone is not lost meanwhile: the server keeps it.
                    if let Some(picture) = self.picture(&avatar).await {
                        self.states
                            .send_replace(LoginState::WaitingConfirm { name, picture });
                    }
                }
                Poll::Confirmed => break,
                Poll::Replaced(new) => {
                    scanned = false;
                    deadline = self.show(&new, true);
                    code = new;
                }
                Poll::Outdated if renewals < MAX_RENEWALS => {
                    renewals += 1;
                    unanswered = 0;
                    scanned = false;
                    sleep(RENEWAL_PAUSE).await;
                    code = self.request_code().await?;
                    deadline = self.show(&code, true);
                }
                Poll::Outdated | Poll::NotWaiting | Poll::Declined => return Err(End::Declined),
            }
        }
        for attempt in 1.. {
            let info = fetch(
                self.http,
                &self.auth,
                &self.profile,
                &self.identity,
                &mut self.credentials,
            );
            match info.await {
                Err(ServiceError::Refused { code: NOT_YET, .. }) if attempt < 3 => {
                    sleep(SETTLE_PAUSE * attempt).await;
                }
                info => return Ok(info?),
            }
        }
        unreachable!("the loop returns")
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
        let given = data["base64_qr"].as_str().unwrap_or_default().trim();
        let png = match BASE64.decode(given) {
            Ok(png) if !png.is_empty() => png,
            _ => sign_in_code(data[NEXT_TOKEN].as_str()?)?,
        };
        Some(Code {
            scan: url("chk_wait_scan")?,
            confirm: url("chk_wait_cfirm")?,
            lifetime: Duration::from_secs(
                data["qr_timeout"].as_u64().unwrap_or(DEFAULT_LIFETIME_S),
            ),
            png,
        })
    }

    /// Of whoever has scanned the code. It is extra, so it may take only a moment.
    async fn picture(&self, address: &str) -> Option<Vec<u8>> {
        let url = Url::parse(address).ok()?;
        let mut picture = Vec::new();
        let sink = |piece: &[u8], _| {
            picture.extend_from_slice(piece);
            picture.len() <= LARGEST_PICTURE
        };
        let status = timeout(PICTURE_PATIENCE, self.http.download(url, sink)).await;
        let is_whole = matches!(status, Ok(Ok(200))) && picture.len() <= LARGEST_PICTURE;
        (is_whole && !picture.is_empty()).then_some(picture)
    }

    /// Returns the moment at which the code stops working.
    fn show(&self, code: &Code, again: bool) -> Instant {
        let lifetime_ms = i64::try_from(code.lifetime.as_millis()).unwrap_or(i64::MAX);
        self.states.send_replace(LoginState::WaitingScan {
            png: code.png.clone(),
            expires_at_ms: now_ms().saturating_add(lifetime_ms),
            again,
        });
        Instant::now() + code.lifetime
    }

    /// See the table in docs/protocol/login.md.
    async fn poll(&mut self, url: Url, scanned: bool) -> Poll {
        let reply = match self.http.get_patiently(url, Some(&self.credentials)).await {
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
        let Ok(answer) = serde_json::from_slice::<Value>(&reply.body) else {
            return Poll::Pending;
        };
        let data = &answer["data"];
        let code = answer["error_code"].as_i64();
        if let Some(cookie) = data[SESSION_COOKIE].as_str() {
            self.credentials.set(SESSION_COOKIE, cookie);
        }
        let signed_in = self.credentials.has(SESSION_COOKIE);
        log::info!("the code was answered with {code:?}, session: {signed_in}");
        let new = |name: &str| data[name].as_str().is_some_and(|text| !text.is_empty());
        if code == Some(-20) || (new("chk_wait_scan") && (new(NEXT_TOKEN) || new("base64_qr"))) {
            let next = self.read_code(data);
            log::info!(
                "the code has changed: picture {}, token {}, addresses {}, usable {}",
                new("base64_qr"),
                new(NEXT_TOKEN),
                new("chk_wait_scan") && new("chk_wait_cfirm"),
                next.is_some()
            );
            return next.map_or(Poll::Outdated, Poll::Replaced);
        }
        let message = answer["error_message"].as_str().unwrap_or_default();
        let message = message.to_lowercase();
        let waiting = message.is_empty() || message.contains("wait") || message.contains("chờ");
        match code {
            _ if signed_in && (code == Some(0) || !data["uid"].is_null()) => Poll::Confirmed,
            Some(0) if !scanned && data.is_object() => {
                let text = |name: &str| data[name].as_str().unwrap_or_default().to_owned();
                Poll::Scanned(text("display_name"), text("avatar"))
            }
            Some(18010) if !scanned => Poll::Outdated,
            Some(18012) if !scanned => Poll::NotWaiting,
            Some(0 | 8 | 18012) => Poll::Pending,
            _ if waiting => Poll::Pending,
            _ => Poll::Declined,
        }
    }
}
