use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use im_auth::{LoginState, PhoneLogin, new_identity, reset_password};
use im_crypto::{RequestCipher, SessionKey, sign};
use im_model::ErrorCode;
use im_transport::{AuthorizedSession, HttpClient, SessionProfile};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;
use url::Url;

type Params = BTreeMap<String, String>;

/// Answers in this order, whatever is asked. Each with its name and what it says.
struct Server {
    answers: Mutex<Vec<(&'static str, Value)>>,
    asked: Mutex<Vec<(String, Value)>>,
}

const KEY: &str = "AAECAwQFBgcICQoLDA0ODw==";

async fn any(
    State(s): State<Arc<Server>>,
    Path((_, name)): Path<(String, String)>,
    Query(mut params): Query<Params>,
) -> Response {
    let signature = params.remove("signkey").unwrap();
    assert_eq!(sign(&name.to_lowercase(), &params), signature, "{name}");
    let cipher = RequestCipher::from_parts(&params["zcid"], &params["zcid_ext"]);
    let body = serde_json::from_slice(&cipher.open(&params["params"]).unwrap()).unwrap();
    s.asked.lock().unwrap().push((name.clone(), body));
    let answer = if name == "getLoginInfo" {
        let fixture = include_str!("../../../docs/protocol/fixtures/login_info.json");
        serde_json::from_str(fixture).unwrap()
    } else {
        let (expected, answer) = s.answers.lock().unwrap().remove(0);
        assert_eq!(name, expected);
        answer
    };
    let reply = Json(json!({"error_code": 0, "data": cipher.seal(&answer.to_string())}));
    let cookie = (name == "loginByResetPwd").then_some("zpw_sek=secret; Path=/; Secure");
    match cookie {
        Some(cookie) => ([(header::SET_COOKIE, cookie)], reply).into_response(),
        None => reply.into_response(),
    }
}

/// Types each time what comes next, and tells which states there were.
async fn reset(
    answers: Vec<(&'static str, Value)>,
    typed: &[&str],
) -> (
    Vec<LoginState>,
    Result<AuthorizedSession, ErrorCode>,
    Vec<(String, Value)>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    let server = Arc::new(Server {
        answers: Mutex::new(answers),
        asked: Mutex::default(),
    });
    let app = Router::new()
        .route("/api/{part}/{name}", get(any))
        .with_state(server.clone());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let (sender, mut states) = watch::channel(LoginState::Requesting);
    let (answer, answers) = mpsc::unbounded_channel();
    let mut typed = typed.iter().map(|text| (*text).to_owned());
    let person = async move {
        let mut seen = Vec::new();
        while states.changed().await.is_ok() {
            let state = states.borrow_and_update().clone();
            let is_asked = matches!(
                state,
                LoginState::Code { .. }
                    | LoginState::NewPassword { .. }
                    | LoginState::Letters { .. }
            );
            if is_asked {
                answer.send(typed.next().unwrap()).unwrap();
            }
            if state != LoginState::Requesting {
                seen.push(state);
            }
        }
        seen
    };
    let profile = SessionProfile::default();
    let identity = new_identity(&profile.user_agent);
    let http = HttpClient::for_tests("TestAgent/1", Duration::from_secs(5));
    let who = PhoneLogin::new("+84 900 000 001", String::new());
    let stop = CancellationToken::new();
    let work = reset_password(&http, url, profile, identity, &who, sender, answers, stop);
    let (result, seen) = tokio::join!(work, person);
    let asked = std::mem::take(&mut *server.asked.lock().unwrap());
    (seen, result, asked)
}

fn ok(data: Value) -> Value {
    json!({"error_code": 0, "data": data})
}

fn no(code: i64) -> Value {
    json!({"error_code": code})
}

fn permission() -> Value {
    ok(json!({"token": "T", "enk": KEY, "requireSEQ": 0, "question": null}))
}

#[tokio::test]
async fn a_code_allows_a_new_password_which_signs_in() {
    let answers = vec![
        ("verifyPhone", ok(json!({}))),
        ("validateActiveCode", no(18019)),
        ("validateActiveCode", permission()),
        ("loginByResetPwd", no(18016)),
        ("loginByResetPwd", ok(json!({}))),
    ];
    let typed = ["111111", " 246810 ", "short", "Mật khẩu 9!"];
    let (seen, session, asked) = reset(answers, &typed).await;
    let session = session.unwrap();
    assert!(session.credentials.has("zpw_sek"));
    assert_eq!(
        seen,
        [
            LoginState::Code { refused: 0 },
            LoginState::Code { refused: 18019 },
            LoginState::NewPassword { refused: 0 },
            LoginState::NewPassword { refused: 18016 },
            LoginState::Authorized,
        ]
    );
    for (name, body) in &asked[..5] {
        assert_eq!(body["phone_num"], "0900000001", "{name}");
        assert_eq!(body["imei"], &*session.identity.device_id);
    }
    assert_eq!(asked[0].1["active_type"], 1);
    assert_eq!(asked[2].1["otp_code"], "246810");
    assert_eq!(asked[2].1["active_type"], 3);
    assert_eq!(asked[2].1["reset_passw"], 1);
    let last = &asked[4].1;
    assert_eq!(last["resetpwd_token"], "T");
    assert_eq!(last["passwd"], last["re_passwd"]);
    let key = SessionKey::from_base64(KEY).unwrap();
    let password = key.open(last["passwd"].as_str().unwrap()).unwrap();
    assert_eq!(password, "Mật khẩu 9!".as_bytes());
}

#[tokio::test]
async fn letters_and_a_number_that_was_asked_for_before_do_not_end_it() {
    let picture = json!({"captcha_img": "/9j/4A==", "token": "P", "expiration_time": 300});
    let answers = vec![
        ("verifyPhone", no(18029)),
        ("getCaptcha", ok(picture)),
        ("verifyPhone", no(18073)),
        ("validateActiveCode", permission()),
        ("loginByResetPwd", ok(json!({}))),
    ];
    let (_, session, asked) = reset(answers, &["AB12", "246810", "abc123"]).await;
    session.unwrap();
    assert_eq!(asked[0].1["cptch_token"], Value::Null);
    assert_eq!(asked[2].1["cptch_token"], "P");
    assert_eq!(asked[2].1["cptch_answer"], "AB12");
}

#[tokio::test]
async fn what_cannot_go_on_says_why() {
    let (seen, result, _) = reset(vec![("verifyPhone", no(18013))], &[]).await;
    assert_eq!(seen, [LoginState::Refused { code: 18013 }]);
    assert_eq!(result.err(), Some(ErrorCode::Rejected));

    let question = ok(json!({"token": "T", "enk": KEY, "requireSEQ": 1, "question": {}}));
    let answers = vec![
        ("verifyPhone", ok(json!({}))),
        ("validateActiveCode", question),
    ];
    let (seen, _, _) = reset(answers, &["246810"]).await;
    assert_eq!(seen.last(), Some(&LoginState::Refused { code: 18036 }));

    // The permission is only good for a while.
    let answers = vec![
        ("verifyPhone", ok(json!({}))),
        ("validateActiveCode", permission()),
        ("loginByResetPwd", no(18055)),
    ];
    let (seen, _, _) = reset(answers, &["246810", "abc123"]).await;
    assert_eq!(seen.last(), Some(&LoginState::Refused { code: 18055 }));
}
