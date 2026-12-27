#![allow(dead_code)] // Not every test file uses every helper.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{OriginalUri, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::{Json, Router};
use im_crypto::SessionKey;
use im_transport::{
    AuthorizedSession, Credentials, DeviceIdentity, Endpoints, HttpClient, Service, SessionProfile,
};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use url::Url;

pub const KEY: &str = "AAECAwQFBgcICQoLDA0ODw==";

/// What one path answers, and what was sent to it.
#[derive(Default)]
pub struct Fake {
    answers: Mutex<HashMap<String, Answer>>,
    pub seen: Mutex<Vec<(String, Value)>>,
}

#[derive(Clone)]
pub enum Answer {
    Data(Value),
    Error(i64),
    Status(u16),
    Never,
    /// Not sealed, as files are.
    Raw(Vec<u8>),
}

impl Fake {
    pub fn answer(&self, path: &str, answer: Answer) {
        self.answers.lock().unwrap().insert(path.into(), answer);
    }

    pub fn bodies(&self, path: &str) -> Vec<Value> {
        let seen = self.seen.lock().unwrap();
        seen.iter()
            .filter(|(p, _)| p == path)
            .map(|(_, body)| body.clone())
            .collect()
    }
}

fn key() -> SessionKey {
    SessionKey::from_base64(KEY).unwrap()
}

type Params = BTreeMap<String, String>;

async fn handle(
    State(fake): State<Arc<Fake>>,
    OriginalUri(uri): OriginalUri,
    Query(query): Query<Params>,
    form: String,
) -> impl IntoResponse {
    if let Some(version) = query.get("zpw_ver") {
        assert_eq!((&**version, &*query["zpw_type"]), ("690", "23"));
    }
    let form: Params = url::form_urlencoded::parse(form.as_bytes())
        .into_owned()
        .collect();
    let sealed = query.get("params").or_else(|| form.get("params"));
    let body = sealed.map_or(Value::Null, |p| {
        serde_json::from_slice(&key().open(p).unwrap()).unwrap_or(json!("empty"))
    });
    let path = uri.path().to_owned();
    let answer = fake.answers.lock().unwrap().get(&path).cloned();
    fake.seen.lock().unwrap().push((path, body));
    let ok = |inner: Value| {
        Json(json!({"error_code": 0, "data": key().seal(inner.to_string().as_bytes())}))
            .into_response()
    };
    match answer.unwrap_or(Answer::Status(404)) {
        Answer::Data(data) => ok(json!({"error_code": 0, "data": data})),
        Answer::Error(code) => ok(json!({"error_code": code, "error_message": "x"})),
        Answer::Status(status) => StatusCode::from_u16(status).unwrap().into_response(),
        Answer::Never => std::future::pending().await,
        Answer::Raw(bytes) => bytes.into_response(),
    }
}

/// A signed-in session whose every service is the fake.
pub async fn start() -> (Arc<Fake>, AuthorizedSession) {
    let fake = Arc::new(Fake::default());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    let app = Router::new().fallback(handle).with_state(fake.clone());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (fake, session(&url))
}

pub fn session(url: &Url) -> AuthorizedSession {
    let services = [
        Service::Profile,
        Service::Conversation,
        Service::Chat,
        Service::Group,
        Service::File,
        Service::Sticker,
        Service::Reaction,
        Service::Board,
    ];
    let mut credentials = Credentials::default();
    credentials.set("zpw_sek", "abc");
    AuthorizedSession {
        remote_uid: "1000001".into(),
        display_name: "Tài khoản Thử".into(),
        notes_id: Some("1000999".into()),
        key: key(),
        credentials,
        endpoints: Endpoints {
            auth: url.clone(),
            sockets: vec![url.clone()],
            services: services.map(|service| (service, vec![url.clone()])).into(),
        },
        identity: DeviceIdentity {
            device_id: "device-0001".into(),
            first_launch_ms: 1,
        },
        profile: SessionProfile::default(),
    }
}

pub fn client() -> HttpClient {
    HttpClient::for_tests("TestAgent/1", Duration::from_millis(400))
}
