use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use im_auth::{LoginState, login_with_qr, new_identity, refresh};
use im_crypto::{RequestCipher, sign};
use im_model::ErrorCode;
use im_transport::{AuthorizedSession, HttpClient, Service, SessionProfile};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;
use url::Url;

type Params = BTreeMap<String, String>;

#[derive(Default)]
struct Server {
    base: String,
    /// Answers to polls, in order. The last one repeats.
    scan: Mutex<VecDeque<(u16, Value)>>,
    confirm: Mutex<VecDeque<(u16, Value)>>,
    qr_error: Option<Value>,
    info_error: Option<Value>,
    devices: Mutex<Vec<String>>,
    info_cookies: Mutex<Vec<String>>,
    requests: Mutex<usize>,
    /// How often the session is still unknown after it was confirmed.
    not_yet: Mutex<usize>,
}

const PNG: &str = "iVBORw0KGgo=";

/// Checks the signature, opens the parameters as the real server would, and returns the
/// cipher together with the request body.
fn open(tag: &str, mut params: Params) -> (RequestCipher, Value) {
    let signature = params.remove("signkey").unwrap();
    // The real server signs whatever it receives, so nothing may have been added.
    assert_eq!(sign(tag, &params), signature, "{tag}");
    assert_eq!(
        (
            &*params["type"],
            &*params["client_version"],
            &*params["enc_ver"]
        ),
        ("23", "690", "v2")
    );

    let requester = &params["zcid"];
    let cipher = RequestCipher::from_parts(requester, &params["zcid_ext"]);
    let body = serde_json::from_slice(&cipher.open(&params["params"]).unwrap()).unwrap();
    (cipher, body)
}

fn sealed(cipher: &RequestCipher, inner: &Value) -> Response {
    Json(json!({"error_code": 0, "data": cipher.seal(&inner.to_string())})).into_response()
}

async fn reqqr(State(s): State<Arc<Server>>, Query(params): Query<Params>) -> Response {
    let (cipher, body) = open("reqqr", params);
    assert_eq!(body["language"], "vi");
    assert!(
        body["client_time"].as_i64().unwrap() < 100_000_000_000,
        "seconds, not milliseconds"
    );
    s.devices
        .lock()
        .unwrap()
        .push(body["imei"].as_str().unwrap().to_owned());
    let ok = json!({"error_code": 0, "data": {
        "base64_qr": PNG, "token_id": "X", "qr_timeout": 180,
        "chk_wait_scan": format!("{}/scan", s.base), "chk_wait_cfirm": format!("{}/confirm", s.base)}});
    sealed(&cipher, s.qr_error.as_ref().unwrap_or(&ok))
}

fn poll(queue: &Mutex<VecDeque<(u16, Value)>>) -> (StatusCode, Json<Value>) {
    let mut queue = queue.lock().unwrap();
    let (status, body) = if queue.len() > 1 {
        queue.pop_front().unwrap()
    } else {
        queue[0].clone()
    };
    (StatusCode::from_u16(status).unwrap(), Json(body))
}

async fn scan(State(s): State<Arc<Server>>) -> Response {
    *s.requests.lock().unwrap() += 1;
    poll(&s.scan).into_response()
}

async fn confirm(State(s): State<Arc<Server>>) -> Response {
    *s.requests.lock().unwrap() += 1;
    let (status, body) = poll(&s.confirm);
    if body["data"]["done"] == true {
        let cookie = format!(
            "zpw_sek=session-{}; Path=/; Secure",
            s.info_cookies.lock().unwrap().len()
        );
        return (status, [(header::SET_COOKIE, cookie)], body).into_response();
    }
    (status, body).into_response()
}

async fn login_info(
    State(s): State<Arc<Server>>,
    headers: HeaderMap,
    Query(params): Query<Params>,
) -> Response {
    let cookie = headers
        .get(header::COOKIE)
        .map_or("", |c| c.to_str().unwrap())
        .to_owned();
    s.info_cookies.lock().unwrap().push(cookie);
    let (cipher, _) = open("getlogininfo", params);
    let mut not_yet = s.not_yet.lock().unwrap();
    if *not_yet > 0 {
        *not_yet -= 1;
        return sealed(&cipher, &json!({"error_code": 102}));
    }
    let fixture = include_str!("../../../docs/protocol/fixtures/login_info.json");
    let info: Value = serde_json::from_str(fixture).unwrap();
    sealed(&cipher, s.info_error.as_ref().unwrap_or(&info))
}

async fn start(mut server: Server) -> (Arc<Server>, Url) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    server.base = format!("http://{}", listener.local_addr().unwrap());
    for (queue, done) in [
        (
            &server.scan,
            json!({"error_code": 0, "data": {"display_name": "Thử", "avatar": format!("{}/avatar", server.base)}}),
        ),
        (
            &server.confirm,
            json!({"error_code": 0, "data": {"done": true, "uid": "1000001"}}),
        ),
    ] {
        let mut queue = queue.lock().unwrap();
        if queue.is_empty() {
            queue.push_back((200, done));
        }
    }
    let server = Arc::new(server);
    let app = Router::new()
        .route("/api/login/reqqr", get(reqqr))
        .route("/scan", get(scan))
        .route("/confirm", get(confirm))
        .route("/api/login/getLoginInfo", get(login_info))
        .route("/avatar", get(async || "a picture"))
        .with_state(server.clone());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let url = Url::parse(&server.base).unwrap();
    (server, url)
}

fn client() -> HttpClient {
    HttpClient::for_tests("TestAgent/1", Duration::from_secs(5))
}

/// Runs a login to its end and returns every state it went through.
async fn login(
    url: Url,
    cancel: CancellationToken,
) -> (Vec<LoginState>, Result<AuthorizedSession, ErrorCode>) {
    let (sender, mut receiver) = watch::channel(LoginState::Requesting);
    let states = tokio::spawn(async move {
        let mut seen = vec![receiver.borrow_and_update().clone()];
        while receiver.changed().await.is_ok() {
            seen.push(receiver.borrow_and_update().clone());
        }
        seen
    });
    let profile = SessionProfile::default();
    let identity = new_identity(&profile.user_agent);
    let result = login_with_qr(&client(), url, profile, identity, sender, cancel).await;
    (states.await.unwrap(), result)
}

#[tokio::test]
async fn whoever_has_scanned_the_code_is_seen() {
    let (_, url) = start(Server::default()).await;
    let (states, session) = login(url, CancellationToken::new()).await;
    session.unwrap();
    let seen = LoginState::WaitingConfirm {
        name: "Thử".into(),
        picture: b"a picture".to_vec(),
    };
    assert!(states.contains(&seen), "{states:?}");
}

#[tokio::test]
async fn happy_path_emits_states_in_order() {
    let server = Server {
        scan: Mutex::new(VecDeque::from([
            (408, json!({})),
            (
                200,
                json!({"error_code": 0, "data": {"display_name": "Thử"}}),
            ),
        ])),
        confirm: Mutex::new(VecDeque::from([
            (
                200,
                json!({"error_code": 18012, "error_message": "waiting"}),
            ),
            (408, json!({})),
            (200, json!({"error_code": 0, "data": {"done": true}})),
        ])),
        ..Server::default()
    };
    let (server, url) = start(server).await;
    let (states, session) = login(url, CancellationToken::new()).await;
    let session = session.unwrap();

    assert_eq!(states[0], LoginState::Requesting);
    assert!(
        matches!(&states[1], LoginState::WaitingScan { png, .. } if png.starts_with(b"\x89PNG"))
    );
    assert_eq!(
        states[2],
        LoginState::WaitingConfirm {
            name: "Thử".into(),
            picture: Vec::new(),
        }
    );
    assert_eq!(states.last(), Some(&LoginState::Authorized));

    assert_eq!(
        (&*session.remote_uid, &*session.display_name),
        ("1000001", "Tài khoản Thử")
    );
    assert!(session.credentials.has("zpw_sek"));
    assert_eq!(
        session.identity.device_id,
        server.devices.lock().unwrap()[0]
    );
    assert_eq!(
        &*server.info_cookies.lock().unwrap()[0],
        "zpw_sek=session-0"
    );
}

#[tokio::test]
async fn only_trusted_endpoints_are_kept() {
    let (_, url) = start(Server::default()).await;
    let endpoints = login(url, CancellationToken::new())
        .await
        .1
        .unwrap()
        .endpoints;

    let sockets: Vec<_> = endpoints.sockets.iter().map(Url::as_str).collect();
    assert_eq!(
        sockets,
        ["wss://ws1-msg.chat.zalo.me/", "wss://ws2-msg.chat.zalo.me/"]
    );
    assert_eq!(endpoints.services[&Service::Chat].len(), 2);
    let people = &endpoints.services[&Service::Profile];
    assert_eq!(people[0].as_str(), "https://tt-profile-wpa.chat.zalo.me/");
    let group = &endpoints.services[&Service::Group];
    assert_eq!(
        group[0].as_str(),
        "https://tt-group-wpa.chat.zalo.me/",
        "a foreign host is replaced"
    );
}

#[tokio::test]
async fn rotated_qr_emits_a_new_image() {
    let scan = Mutex::new(VecDeque::from([
        (
            200,
            json!({"error_code": -20, "data": {"base64_qr": "iVBORw0KGgoB", "rotate": true}}),
        ),
        (
            200,
            json!({"error_code": 0, "data": {"display_name": "Thử"}}),
        ),
    ]));
    let server = Server {
        scan,
        ..Server::default()
    };
    let (server, url) = start(server).await;
    {
        let mut scan = server.scan.lock().unwrap();
        scan[0].1["data"]["chk_wait_scan"] = json!(format!("{}/scan", server.base));
        scan[0].1["data"]["chk_wait_cfirm"] = json!(format!("{}/confirm", server.base));
    }
    let (states, result) = login(url, CancellationToken::new()).await;
    result.unwrap();
    let images: Vec<_> = states
        .iter()
        .filter_map(|s| {
            if let LoginState::WaitingScan { png, .. } = s {
                Some(png.len())
            } else {
                None
            }
        })
        .collect();
    assert_eq!(images, [8, 9]);
}

#[tokio::test]
async fn limited_reports_seconds() {
    let server = Server {
        qr_error: Some(
            json!({"error_code": 18012, "error_message": "x", "data": {"time_left": 44_100}}),
        ),
        ..Server::default()
    };
    let (_, url) = start(server).await;
    let (states, result) = login(url, CancellationToken::new()).await;
    assert_eq!(result.err(), Some(ErrorCode::RateLimited));
    assert_eq!(
        states.last(),
        Some(&LoginState::Limited { retry_after_s: 45 })
    );
}

#[tokio::test]
async fn declining_on_the_phone_ends_as_expired() {
    let server = Server {
        confirm: Mutex::new(VecDeque::from([(
            200,
            json!({"error_code": -13, "error_message": "User reject"}),
        )])),
        ..Server::default()
    };
    let (_, url) = start(server).await;
    let (states, result) = login(url, CancellationToken::new()).await;
    assert_eq!(result.err(), Some(ErrorCode::Rejected));
    assert_eq!(states.last(), Some(&LoginState::Expired));
}

#[tokio::test]
async fn a_refused_session_is_reported() {
    let server = Server {
        info_error: Some(json!({"error_code": 600, "error_message": "x"})),
        ..Server::default()
    };
    let (_, url) = start(server).await;
    let (states, result) = login(url, CancellationToken::new()).await;
    assert_eq!(result.err(), Some(ErrorCode::SessionExpired));
    assert_eq!(
        states.last(),
        Some(&LoginState::Failed(ErrorCode::SessionExpired))
    );
}

#[tokio::test]
async fn an_unreachable_server_is_a_network_error() {
    let url = Url::parse("http://127.0.0.1:1").unwrap();
    let (states, result) = login(url, CancellationToken::new()).await;
    assert_eq!(result.err(), Some(ErrorCode::Network));
    assert_eq!(states.last(), Some(&LoginState::Failed(ErrorCode::Network)));
}

#[tokio::test]
async fn cancel_stops_polling() {
    let server = Server {
        scan: Mutex::new(VecDeque::from([(408, json!({}))])),
        ..Server::default()
    };
    let (server, url) = start(server).await;
    let cancel = CancellationToken::new();
    let task = tokio::spawn(login(url, cancel.clone()));
    let polling = async {
        while *server.requests.lock().unwrap() == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(5), polling)
        .await
        .expect("no polling");
    cancel.cancel();
    let (_, result) = tokio::time::timeout(Duration::from_secs(1), task)
        .await
        .unwrap()
        .unwrap();
    assert!(result.is_err());

    let polled = *server.requests.lock().unwrap();
    tokio::time::sleep(Duration::from_millis(1_200)).await;
    assert_eq!(*server.requests.lock().unwrap(), polled);
}

#[tokio::test]
async fn two_logins_in_parallel_share_nothing() {
    let (a, url_a) = start(Server::default()).await;
    let (b, url_b) = start(Server::default()).await;
    b.info_cookies.lock().unwrap().push(String::new()); // Makes B's cookie differ from A's.
    let (one, two) = tokio::join!(
        login(url_a, CancellationToken::new()),
        login(url_b, CancellationToken::new())
    );
    let (one, two) = (one.1.unwrap(), two.1.unwrap());

    assert_ne!(one.identity.device_id, two.identity.device_id);
    assert_eq!(&*a.info_cookies.lock().unwrap()[0], "zpw_sek=session-0");
    assert_eq!(&*b.info_cookies.lock().unwrap()[1], "zpw_sek=session-1");
}

#[tokio::test]
async fn refresh_keeps_the_identity_and_notices_expiry() {
    let (server, url) = start(Server::default()).await;
    let mut session = login(url, CancellationToken::new()).await.1.unwrap();
    let device = session.identity.device_id.clone();
    session.endpoints.sockets.clear();
    refresh(&client(), &mut session).await.unwrap();
    assert_eq!(session.endpoints.sockets.len(), 2);
    assert_eq!(session.identity.device_id, device);
    assert_eq!(server.info_cookies.lock().unwrap().len(), 2);

    let expired = Server {
        info_error: Some(json!({"error_code": -102})),
        ..Server::default()
    };
    session.endpoints.auth = start(expired).await.1;
    assert_eq!(
        refresh(&client(), &mut session).await,
        Err(ErrorCode::SessionExpired)
    );
    assert!(session.credentials.has("zpw_sek"), "what we had is kept");
}

#[test]
fn device_ids_have_the_expected_shape() {
    let id = new_identity("TestAgent/1").device_id;
    let (uuid, hash) = id.split_at(36);
    assert_eq!(
        uuid.split('-').map(str::len).collect::<Vec<_>>(),
        [8, 4, 4, 4, 12]
    );
    assert_eq!(uuid.as_bytes()[14], b'4');
    assert_eq!(hash.len(), 33);
    assert!(hash.starts_with('-'));
}

fn pages(answers: Vec<(u16, Value)>) -> Mutex<VecDeque<(u16, Value)>> {
    Mutex::new(answers.into())
}

fn scanned() -> (u16, Value) {
    let answer = json!({"error_code": 0, "data": {"display_name": "Thử"}});
    (200, answer)
}

#[tokio::test]
async fn unclear_answers_mean_waiting() {
    let server = Server {
        scan: pages(vec![
            (200, json!(null)),
            (200, json!({"error_code": 8, "error_message": "x"})),
            (200, json!({"error_code": -1})),
            (
                200,
                json!({"error_code": -1, "error_message": "Waiting for scan"}),
            ),
            scanned(),
        ]),
        ..Server::default()
    };
    let (_, url) = start(server).await;
    login(url, CancellationToken::new()).await.1.unwrap();
}

#[tokio::test]
async fn a_scan_may_be_answered_with_another_code_to_scan() {
    let server = Server {
        scan: pages(vec![
            (
                200,
                json!({"error_code": -20, "data": {"ntk": "zaloqr:v2_X", "base64_qr": ""}}),
            ),
            scanned(),
        ]),
        ..Server::default()
    };
    let (server, url) = start(server).await;
    {
        let mut scan = server.scan.lock().unwrap();
        scan[0].1["data"]["chk_wait_scan"] = json!(format!("{}/scan", server.base));
        scan[0].1["data"]["chk_wait_cfirm"] = json!(format!("{}/confirm", server.base));
    }
    let (states, session) = login(url, CancellationToken::new()).await;
    session.unwrap();
    let codes: Vec<_> = states
        .iter()
        .filter_map(|state| match state {
            LoginState::WaitingScan { png, again, .. } => Some((png.len(), *again)),
            _ => None,
        })
        .collect();
    assert_eq!(codes.len(), 2);
    assert!(!codes[0].1 && codes[1].1);
    assert!(codes[1].0 > 200, "a picture of our own");
    assert_eq!(
        server.devices.lock().unwrap().len(),
        1,
        "the same attempt goes on"
    );
}

#[tokio::test]
async fn a_dead_code_is_renewed() {
    let dead = json!({"error_code": 18012, "error_message": "Invalid status"});
    for answers in [
        vec![
            (
                200,
                json!({"error_code": 18010, "error_message": "Expired"}),
            ),
            scanned(),
        ],
        vec![
            (200, dead.clone()),
            (200, dead.clone()),
            (200, dead),
            scanned(),
        ],
    ] {
        let server = Server {
            scan: pages(answers),
            ..Server::default()
        };
        let (server, url) = start(server).await;
        login(url, CancellationToken::new()).await.1.unwrap();
        assert_eq!(server.devices.lock().unwrap().len(), 2);
    }
}

#[tokio::test]
async fn a_code_that_changes_with_nothing_to_draw_is_renewed() {
    let changed = json!({"error_code": -20, "data": {"base64_qr": "", "chk_wait_scan": "x"}});
    let server = Server {
        scan: pages(vec![(200, changed), scanned()]),
        ..Server::default()
    };
    let (server, url) = start(server).await;
    let (states, session) = login(url, CancellationToken::new()).await;
    session.unwrap();
    let shown = |s: &&LoginState| matches!(s, LoginState::WaitingScan { .. });
    assert_eq!(states.iter().filter(shown).count(), 2);
    assert_eq!(server.devices.lock().unwrap().len(), 2, "asked twice");
}

#[tokio::test]
async fn a_refused_request_tells_the_servers_code() {
    let server = Server {
        qr_error: Some(json!({"error_code": 18022, "error_message": "Invalid Signature"})),
        ..Server::default()
    };
    let (_, url) = start(server).await;
    let (states, result) = login(url, CancellationToken::new()).await;
    assert_eq!(states.last(), Some(&LoginState::Refused { code: 18022 }));
    assert_eq!(result.err(), Some(ErrorCode::Rejected));
}

#[tokio::test]
async fn a_session_that_is_not_known_yet_is_asked_for_again() {
    let server = Server {
        not_yet: Mutex::new(2),
        ..Server::default()
    };
    let (server, url) = start(server).await;
    login(url, CancellationToken::new()).await.1.unwrap();
    assert_eq!(server.info_cookies.lock().unwrap().len(), 3);
}
