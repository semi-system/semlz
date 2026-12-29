use std::collections::HashMap;
use std::fs;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Multipart, OriginalUri, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use im_crypto::SessionKey;
use im_media::{LocalFile, upload, upload_voice};
use im_model::{ConversationId, ConversationKind, ErrorCode};
use im_transport::{
    AuthorizedSession, Credentials, DeviceIdentity, Endpoints, HttpClient, Service, SessionProfile,
};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use url::Url;

const KEY: &str = "AAECAwQFBgcICQoLDA0ODw==";

/// Path, type, parameters, file name and bytes.
type Piece = (String, String, Value, String, Vec<u8>);

#[derive(Default)]
struct Fake {
    pieces: Mutex<Vec<Piece>>,
    /// How many requests fail before the next one works.
    failing: Mutex<usize>,
    answer: Mutex<Value>,
}

async fn take(
    State(fake): State<Arc<Fake>>,
    OriginalUri(uri): OriginalUri,
    Query(query): Query<HashMap<String, String>>,
    mut form: Multipart,
) -> Response {
    let field = form.next_field().await.unwrap().unwrap();
    assert_eq!(field.name(), Some("chunkContent"));
    let name = field.file_name().unwrap().to_owned();
    let bytes = field.bytes().await.unwrap().to_vec();
    {
        let mut failing = fake.failing.lock().unwrap();
        if *failing > 0 {
            *failing -= 1;
            return StatusCode::BAD_GATEWAY.into_response();
        }
    }
    let key = SessionKey::from_base64(KEY).unwrap();
    let params = serde_json::from_slice(&key.open(&query["params"]).unwrap()).unwrap();
    let piece = (
        uri.path().to_owned(),
        query["type"].clone(),
        params,
        name,
        bytes,
    );
    fake.pieces.lock().unwrap().push(piece);
    let inner = fake.answer.lock().unwrap().to_string();
    Json(json!({"error_code": 0, "data": key.seal(inner.as_bytes())})).into_response()
}

async fn start(answer: Value) -> (Arc<Fake>, AuthorizedSession, HttpClient) {
    let fake = Arc::new(Fake {
        answer: Mutex::new(answer),
        ..Fake::default()
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    let app = Router::new()
        .fallback(take)
        .layer(axum::extract::DefaultBodyLimit::disable())
        .with_state(fake.clone());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mut credentials = Credentials::default();
    credentials.set("zpw_sek", "abc");
    let session = AuthorizedSession {
        remote_uid: "1000001".into(),
        display_name: String::new(),
        notes_id: None,
        key: SessionKey::from_base64(KEY).unwrap(),
        credentials,
        endpoints: Endpoints {
            auth: url.clone(),
            sockets: vec![],
            services: [(Service::File, vec![url])].into(),
        },
        identity: DeviceIdentity {
            device_id: "device-0001".into(),
            first_launch_ms: 1,
        },
        profile: SessionProfile::default(),
    };
    (
        fake,
        session,
        HttpClient::for_tests("TestAgent/1", Duration::from_secs(5)),
    )
}

fn to(kind: ConversationKind) -> ConversationId {
    ConversationId {
        kind,
        remote_id: "7".into(),
    }
}

fn file(name: &str, bytes: &[u8]) -> (tempfile::TempDir, LocalFile) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(name);
    fs::write(&path, bytes).unwrap();
    let file = LocalFile::look(&path).unwrap();
    (folder, file)
}

#[tokio::test]
async fn a_large_file_goes_in_pieces_that_make_up_the_whole() {
    let (fake, session, http) =
        start(json!({"error_code": 0, "data": {"fileId": 55, "clientFileId": "123"}})).await;
    let content: Vec<u8> = (0..5_000_000_u32).map(|n| (n % 251) as u8).collect();
    // Windows cannot have the first one.
    let names = ["Dự án \"A\".zip", "Dự án _A_.zip"];
    let (_folder, file) = file(names[usize::from(cfg!(windows))], &content);
    let mut heard = Vec::new();
    let done = upload(
        &http,
        &session,
        &to(ConversationKind::Group),
        99,
        &file,
        None,
        |bytes| heard.push(bytes),
    )
    .await
    .unwrap();
    assert_eq!(
        (&*done.id, done.client_id, &*done.url),
        ("55", Some(123), "")
    );
    assert_eq!(done.checksum, md5(&content));
    assert_eq!(heard, [2 << 20, 4 << 20, 5_000_000]);

    let pieces = fake.pieces.lock().unwrap();
    assert_eq!(pieces.len(), 3);
    let whole: Vec<u8> = pieces.iter().flat_map(|piece| piece.4.clone()).collect();
    assert!(whole == content);
    let (path, kind, params, ..) = &pieces[1];
    assert_eq!((&**path, &**kind), ("/api/group/asyncfile/upload", "11"));
    assert_eq!(
        *params,
        json!({"totalChunk": 3, "fileName": "Dự án _A_.zip", "clientId": 99, "totalSize": 5_000_000, "imei": "device-0001",
            "isE2EE": 0, "jxl": 0, "chunkId": 2, "grid": "7"})
    );
}

fn md5(bytes: &[u8]) -> String {
    use md5::Digest;
    let sum = md5::Md5::digest(bytes);
    sum.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[tokio::test]
async fn a_picture_gets_its_addresses() {
    let answer = json!({"photoId": "9", "normalUrl": "https://f.zdn.vn/n", "hdUrl": "https://f.zdn.vn/h", "thumbUrl": "https://f.zdn.vn/t"});
    let (fake, session, http) = start(answer).await;
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(30, 20)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let (_folder, file) = file("ảnh.PNG", png.get_ref());
    assert_eq!(file.picture, Some((30, 20)));
    let done = upload(
        &http,
        &session,
        &to(ConversationKind::Direct),
        99,
        &file,
        None,
        |_| {},
    )
    .await
    .unwrap();
    assert_eq!(
        (&*done.id, &*done.url, &*done.best, &*done.thumb),
        (
            "9",
            "https://f.zdn.vn/n",
            "https://f.zdn.vn/h",
            "https://f.zdn.vn/t"
        )
    );
    let piece = &fake.pieces.lock().unwrap()[0];
    assert_eq!(
        (&*piece.0, &*piece.1, &piece.2["toid"]),
        ("/api/message/photo_original/upload", "2", &json!("7"))
    );
}

#[tokio::test]
async fn a_piece_is_tried_again_but_not_for_ever() {
    let (fake, session, http) = start(json!({"fileId": "5"})).await;
    let (_folder, file) = file("a.txt", b"abc");
    *fake.failing.lock().unwrap() = 2;
    upload(
        &http,
        &session,
        &to(ConversationKind::Direct),
        1,
        &file,
        None,
        |_| {},
    )
    .await
    .unwrap();
    assert_eq!(fake.pieces.lock().unwrap().len(), 1);
    *fake.failing.lock().unwrap() = 3;
    let given_up = upload(
        &http,
        &session,
        &to(ConversationKind::Direct),
        1,
        &file,
        None,
        |_| {},
    )
    .await;
    assert!(given_up.is_err());
}

#[tokio::test]
async fn refusals_and_changes_are_errors() {
    let (fake, session, http) = start(json!({"error_code": 1})).await;
    let (folder, file) = file("a.txt", b"abc");
    let result = upload(
        &http,
        &session,
        &to(ConversationKind::Direct),
        1,
        &file,
        None,
        |_| {},
    )
    .await;
    assert_eq!(result, Err(ErrorCode::Rejected));
    *fake.answer.lock().unwrap() = json!({"something": "else"});
    let result = upload(
        &http,
        &session,
        &to(ConversationKind::Direct),
        1,
        &file,
        None,
        |_| {},
    )
    .await;
    assert_eq!(result, Err(ErrorCode::Rejected));
    fs::write(folder.path().join("a.txt"), "x").unwrap();
    let result = upload(
        &http,
        &session,
        &to(ConversationKind::Direct),
        1,
        &file,
        None,
        |_| {},
    )
    .await;
    assert_eq!(result, Err(ErrorCode::NotFound), "shorter than before");
}

#[test]
fn what_cannot_be_sent_is_refused_before() {
    let folder = tempfile::tempdir().unwrap();
    let empty = folder.path().join("a.txt");
    fs::write(&empty, "").unwrap();
    assert_eq!(LocalFile::look(&empty), Err(ErrorCode::Rejected));
    assert_eq!(LocalFile::look(folder.path()), Err(ErrorCode::Rejected));
    assert_eq!(
        LocalFile::look(&folder.path().join("none")),
        Err(ErrorCode::NotFound)
    );
    let fake = folder.path().join("a.jpg");
    fs::write(&fake, "not a picture").unwrap();
    assert_eq!(
        LocalFile::look(&fake).unwrap().picture,
        None,
        "sent as a file"
    );
}

#[tokio::test]
async fn a_recording_goes_in_one_piece() {
    let (fake, session, http) = start(json!({"fileId": 55})).await;
    let done = upload_voice(
        &http,
        &session,
        &to(ConversationKind::Direct),
        99,
        vec![7; 300],
        1_200,
        false,
    )
    .await
    .unwrap();
    assert_eq!((&*done.id, &*done.best), ("55", ""));
    {
        let pieces = fake.pieces.lock().unwrap();
        let (path, kind, params, ..) = &pieces[0];
        assert_eq!((&**path, &**kind), ("/api/message/voice/upload", "2"));
        assert_eq!(
            *params,
            json!({"clientId": "99", "fileName": "voice-99.aac", "fileSize": 300, "totalSize": 300, "totalChunk": 1,
                "chunkId": 1, "duration": 2, "fileType": "aac", "imei": "device-0001", "isE2EE": 0, "toid": "7"})
        );
        assert_eq!(pieces[0].4, [7; 300]);
    }
    // The addresses may be there at once.
    *fake.answer.lock().unwrap() =
        json!({"5": "https://v.zdn.vn/a.amr", "6": "https://v.zdn.vn/a.aac"});
    let done = upload_voice(
        &http,
        &session,
        &to(ConversationKind::Group),
        99,
        vec![7],
        10,
        false,
    )
    .await
    .unwrap();
    assert_eq!(
        (&*done.url, &*done.best),
        ("https://v.zdn.vn/a.amr", "https://v.zdn.vn/a.aac")
    );
    assert_eq!(fake.pieces.lock().unwrap()[1].0, "/api/group/voice/upload");
    *fake.answer.lock().unwrap() = json!({});
    let group = to(ConversationKind::Group);
    let refused = upload_voice(&http, &session, &group, 99, vec![7], 10, false);
    assert_eq!(refused.await, Err(ErrorCode::Rejected));
}
