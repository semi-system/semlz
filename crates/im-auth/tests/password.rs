use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Query, State};
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use im_auth::{LoginState, PhoneLogin, login_with_password, new_identity};
use im_crypto::{RequestCipher, seal_password, sign};
use im_model::ErrorCode;
use im_transport::{AuthorizedSession, HttpClient, SessionProfile};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;
use url::Url;

type Params = BTreeMap<String, String>;

struct Server {
    /// What the password request is answered with, and the cookie that comes along.
    answer: Value,
    cookie: Option<&'static str>,
    delay: Duration,
    asked: Mutex<Vec<Value>>,
    info_cookies: Mutex<Vec<String>>,
}

impl Default for Server {
    fn default() -> Self {
        Self {
            answer: json!({"error_code": 0, "data": {}}),
            cookie: Some("zpw_sek=secret; Path=/; Secure"),
            delay: Duration::ZERO,
            asked: Mutex::default(),
            info_cookies: Mutex::default(),
        }
    }
}

fn open(tag: &str, mut params: Params, unsigned: Option<&str>) -> (RequestCipher, Value) {
    let signature = params.remove("signkey").unwrap();
    if let Some(unsigned) = unsigned {
        assert!(params.remove(unsigned).is_some(), "{unsigned}");
    }
    assert_eq!(sign(tag, &params), signature, "{tag}");
    let cipher = RequestCipher::from_parts(&params["zcid"], &params["zcid_ext"]);
    let body = serde_json::from_slice(&cipher.open(&params["params"]).unwrap()).unwrap();
    (cipher, body)
}

fn sealed(cipher: &RequestCipher, inner: &Value) -> Response {
    Json(json!({"error_code": 0, "data": cipher.seal(&inner.to_string())})).into_response()
}

async fn by_password(State(s): State<Arc<Server>>, Query(params): Query<Params>) -> Response {
    let (cipher, body) = open("loginbypasswv2", params, Some("ref"));
    s.asked.lock().unwrap().push(body);
    tokio::time::sleep(s.delay).await;
    let mut response = sealed(&cipher, &s.answer);
    if let Some(cookie) = s.cookie {
        let cookie = cookie.parse().unwrap();
        response.headers_mut().insert(header::SET_COOKIE, cookie);
    }
    response
}

async fn login_info(
    State(s): State<Arc<Server>>,
    headers: HeaderMap,
    Query(params): Query<Params>,
) -> Response {
    let cookie = headers[header::COOKIE].to_str().unwrap().to_owned();
    s.info_cookies.lock().unwrap().push(cookie);
    let (cipher, _) = open("getlogininfo", params, None);
    let fixture = include_str!("../../../docs/protocol/fixtures/login_info.json");
    sealed(&cipher, &serde_json::from_str(fixture).unwrap())
}

async fn start(server: Server) -> (Arc<Server>, Url) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    let server = Arc::new(server);
    let app = Router::new()
        .route("/api/login/loginByPasswv2", post(by_password))
        .route("/api/login/getLoginInfo", get(login_info))
        .with_state(server.clone());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (server, url)
}

async fn login(
    url: Url,
    phone: &str,
    cancel: CancellationToken,
) -> (LoginState, Result<AuthorizedSession, ErrorCode>) {
    let (sender, receiver) = watch::channel(LoginState::Requesting);
    let profile = SessionProfile::default();
    let identity = new_identity(&profile.user_agent);
    let http = HttpClient::for_tests("TestAgent/1", Duration::from_secs(5));
    let who = PhoneLogin::new(phone, "Mật khẩu 9!".to_owned());
    let result = login_with_password(&http, url, profile, identity, &who, sender, cancel).await;
    (receiver.borrow().clone(), result)
}

async fn login_to(server: Server) -> (LoginState, Result<AuthorizedSession, ErrorCode>) {
    let (_, url) = start(server).await;
    login(url, "0900000001", CancellationToken::new()).await
}

#[tokio::test]
async fn a_correct_password_gives_a_session() {
    let (server, url) = start(Server::default()).await;
    let (state, session) = login(url, "0900000001", CancellationToken::new()).await;
    let session = session.unwrap();

    assert_eq!(state, LoginState::Authorized);
    assert_eq!(session.remote_uid, "1000001");
    assert!(session.credentials.has("zpw_sek"));
    assert_eq!(*server.info_cookies.lock().unwrap(), ["zpw_sek=secret"]);

    let asked = &server.asked.lock().unwrap()[0];
    let device = &*session.identity.device_id;
    let salt = asked["salt"].as_str().unwrap();
    assert_eq!(asked["imei"], device);
    assert_eq!(asked["iso_country_code"], "VN");
    assert_eq!(
        asked["password"],
        seal_password("0900000001", device, salt, "Mật khẩu 9!")
    );
}

#[tokio::test]
async fn numbers_are_sent_the_way_they_are_dialled_at_home() {
    let (server, url) = start(Server::default()).await;
    for typed in [
        "+84 900 000 001",
        "84900000001",
        "900000001",
        "0900.000.001",
    ] {
        login(url.clone(), typed, CancellationToken::new())
            .await
            .1
            .unwrap();
    }
    for asked in &*server.asked.lock().unwrap() {
        assert_eq!(asked["phone_num"], "0900000001");
    }
}

#[tokio::test]
async fn the_session_cookie_may_come_in_the_answer_itself() {
    let (state, session) = login_to(Server {
        answer: json!({"error_code": 0, "data": {"zpw_sek": "inside"}}),
        cookie: None,
        ..Server::default()
    })
    .await;
    assert_eq!(state, LoginState::Authorized);
    assert!(session.unwrap().credentials.has("zpw_sek"));
}

#[tokio::test]
async fn a_refusal_keeps_the_servers_code() {
    for code in [600, 18_012, 99_999] {
        let (state, result) = login_to(Server {
            answer: json!({"error_code": code, "error_message": "x"}),
            cookie: None,
            ..Server::default()
        })
        .await;
        assert_eq!(state, LoginState::Refused { code });
        assert_eq!(result.err(), Some(ErrorCode::Rejected));
    }
}

#[tokio::test]
async fn an_answer_without_a_session_is_not_a_success() {
    let (state, result) = login_to(Server {
        cookie: None,
        ..Server::default()
    })
    .await;
    assert_eq!(state, LoginState::Refused { code: 0 });
    assert!(result.is_err());
}

#[tokio::test]
async fn an_unreachable_server_is_a_network_error() {
    let url = Url::parse("http://127.0.0.1:1").unwrap();
    let (state, result) = login(url, "0900000001", CancellationToken::new()).await;
    assert_eq!(state, LoginState::Failed(ErrorCode::Network));
    assert_eq!(result.err(), Some(ErrorCode::Network));
}

#[tokio::test]
async fn cancelling_ends_the_attempt_at_once() {
    let (_, url) = start(Server {
        delay: Duration::from_secs(4),
        ..Server::default()
    })
    .await;
    let cancel = CancellationToken::new();
    let task = tokio::spawn(login(url, "0900000001", cancel.clone()));
    tokio::time::sleep(Duration::from_millis(100)).await;
    cancel.cancel();
    let ended = tokio::time::timeout(Duration::from_secs(1), task).await;
    assert!(ended.unwrap().unwrap().1.is_err());
}

#[test]
fn the_password_never_shows_in_debug_output() {
    let who = PhoneLogin::new("0900000001", "hunter2".to_owned());
    let text = format!("{who:?}");
    assert!(
        !text.contains("hunter2") && !text.contains("0900000001"),
        "{text}"
    );
}
