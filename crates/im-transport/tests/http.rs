use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use futures_util::FutureExt;
use im_transport::{Credentials, HttpClient, NetError};
use tokio::net::TcpListener;
use url::Url;

type Seen = Arc<Mutex<Vec<(String, Option<String>)>>>;

/// Records which cookie came with which `who`.
async fn who(
    State(seen): State<Seen>,
    Query(query): Query<Vec<(String, String)>>,
    headers: HeaderMap,
) -> &'static str {
    let cookie = headers
        .get(header::COOKIE)
        .map(|c| c.to_str().unwrap().to_owned());
    seen.lock().unwrap().push((query[0].1.clone(), cookie));
    "ok"
}

async fn server() -> (Url, Seen) {
    let seen = Seen::default();
    let app = Router::new()
        .route("/who", get(who))
        .route(
            "/headers",
            get(|headers: HeaderMap| async move { format!("{headers:?}") }),
        )
        .route("/form", post(|body: String| async move { body }))
        .route(
            "/missing",
            get(|| async { (StatusCode::NOT_FOUND, "nope") }),
        )
        .route(
            "/away",
            get(|| async {
                (
                    StatusCode::FOUND,
                    [(header::LOCATION, "http://example.com/")],
                )
            }),
        )
        .route(
            "/moved",
            get(|| async { (StatusCode::FOUND, [(header::LOCATION, "/file")]) }),
        )
        .route(
            "/loop",
            get(|| async { (StatusCode::FOUND, [(header::LOCATION, "/loop")]) }),
        )
        .route(
            "/file",
            get(|headers: HeaderMap| async move {
                assert!(headers.get(header::COOKIE).is_none());
                vec![7_u8; 300_000]
            }),
        )
        .route(
            "/stalled",
            get(|| async {
                let pieces = futures_util::stream::iter([Ok::<_, std::io::Error>("one")]);
                axum::body::Body::from_stream(futures_util::StreamExt::chain(
                    pieces,
                    futures_util::stream::pending(),
                ))
            }),
        )
        .route(
            "/slow",
            get(|| async { tokio::time::sleep(Duration::from_secs(30)).await }),
        )
        .route(
            "/huge",
            get(|| async { vec![0_u8; HttpClient::MAX_BODY + 1] }),
        )
        .route(
            "/cookies",
            get(|| async {
                let mut headers = HeaderMap::new();
                for cookie in ["zpw_sek=abc; Path=/; Secure", "old=; Max-Age=0", "lang=vi"] {
                    headers.append(header::SET_COOKIE, HeaderValue::from_static(cookie));
                }
                (headers, "").into_response()
            }),
        )
        .with_state(seen.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (url, seen)
}

fn client() -> HttpClient {
    HttpClient::for_tests("TestAgent/1", Duration::from_millis(500))
}

fn cookie(name: &str, value: &str) -> Credentials {
    let mut credentials = Credentials::default();
    credentials.set(name, value);
    credentials
}

#[tokio::test]
async fn credentials_are_sent_only_when_passed() {
    let (url, seen) = server().await;
    let client = client();
    client
        .get(url.join("/who?w=none").unwrap(), None)
        .await
        .unwrap();
    client
        .get(url.join("/who?w=a").unwrap(), Some(&cookie("s", "1")))
        .await
        .unwrap();
    client
        .get(url.join("/who?w=none").unwrap(), None)
        .await
        .unwrap();

    let seen = seen.lock().unwrap();
    assert_eq!(seen[0], ("none".into(), None));
    assert_eq!(seen[1], ("a".into(), Some("s=1".into())));
    assert_eq!(seen[2], ("none".into(), None));
}

#[tokio::test(flavor = "multi_thread")]
async fn two_credentials_never_mix() {
    let (url, seen) = server().await;
    let client = Arc::new(client());
    let tasks: Vec<_> = (0..200)
        .map(|n| {
            let (client, who) = (client.clone(), if n % 2 == 0 { "a" } else { "b" });
            let url = url.join(&format!("/who?w={who}")).unwrap();
            tokio::spawn(async move { client.get(url, Some(&cookie("s", who))).await.unwrap() })
        })
        .collect();
    for task in tasks {
        task.await.unwrap();
    }

    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 200);
    assert!(
        seen.iter()
            .all(|(who, cookie)| cookie.as_deref() == Some(&format!("s={who}")))
    );
}

#[tokio::test]
async fn a_server_cannot_plant_cookies_behind_our_back() {
    let (url, seen) = server().await;
    let client = client();
    client
        .get(url.join("/cookies").unwrap(), None)
        .await
        .unwrap();
    client
        .get(url.join("/who?w=x").unwrap(), None)
        .await
        .unwrap();
    assert_eq!(seen.lock().unwrap()[0].1, None);
}

#[tokio::test]
async fn identifying_headers_are_set() {
    let (url, _) = server().await;
    let reply = client()
        .get(url.join("/headers").unwrap(), None)
        .await
        .unwrap();
    let text = String::from_utf8(reply.body.to_vec()).unwrap();
    for wanted in [
        "TestAgent/1",
        r#""origin": "https://chat.zalo.me""#,
        r#""referer": "https://chat.zalo.me/""#,
    ] {
        assert!(text.contains(wanted), "{text}");
    }
}

#[tokio::test]
async fn forms_are_encoded() {
    let (url, _) = server().await;
    let form = [("params", "a+b/c=="), ("x", "ạ&")];
    let reply = client()
        .post_form(url.join("/form").unwrap(), &form, None)
        .await
        .unwrap();
    assert_eq!(&reply.body[..], b"params=a%2Bb%2Fc%3D%3D&x=%E1%BA%A1%26");
}

#[tokio::test]
async fn status_and_redirects_are_reported_not_followed() {
    let (url, _) = server().await;
    let client = client();
    assert_eq!(
        client
            .get(url.join("/missing").unwrap(), None)
            .await
            .unwrap()
            .status,
        404
    );
    assert_eq!(
        client
            .get(url.join("/away").unwrap(), None)
            .await
            .unwrap()
            .status,
        302
    );
}

#[tokio::test]
async fn failures_say_whether_the_request_left() {
    let (url, _) = server().await;
    let client = client();
    assert_eq!(
        client
            .get(url.join("/slow").unwrap(), None)
            .await
            .unwrap_err(),
        NetError::NoReply
    );
    assert_eq!(
        client
            .get(url.join("/huge").unwrap(), None)
            .await
            .unwrap_err(),
        NetError::TooLarge
    );
    let closed = Url::parse("http://127.0.0.1:1/").unwrap();
    assert_eq!(
        client.get(closed, None).await.unwrap_err(),
        NetError::Offline
    );
}

#[tokio::test]
async fn a_dropped_connection_counts_as_sent() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = [0; 1024];
            let _ = tokio::io::AsyncReadExt::read(&mut socket, &mut buffer).await;
        }
    });
    assert_eq!(
        client()
            .post_form(url, &[("a", "b")], None)
            .await
            .unwrap_err(),
        NetError::NoReply
    );
}

#[tokio::test]
async fn untrusted_hosts_are_refused_before_connecting() {
    let strict = HttpClient::new("TestAgent/1");
    let (url, seen) = server().await;
    let result = strict
        .get(url.join("/who?w=x").unwrap(), Some(&cookie("s", "1")))
        .await;
    assert_eq!(result.unwrap_err(), NetError::BlockedHost);
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn credentials_collect_and_drop_cookies() {
    let (url, _) = server().await;
    let mut credentials = cookie("old", "x");
    let reply = client()
        .get(url.join("/cookies").unwrap(), None)
        .await
        .unwrap();
    credentials.absorb(&reply.headers);

    assert!(credentials.has("zpw_sek") && credentials.has("lang") && !credentials.has("old"));
    assert_eq!(&*credentials.header(), "lang=vi; zpw_sek=abc");
    assert!(!format!("{credentials:?}").contains("abc"));
}

#[test]
fn expired_and_empty_cookies_are_removed() {
    for gone in [
        "s=EXPIRED",
        "s=",
        "s=1; Max-Age=-5",
        "s=1; expires=Thu, 01 Jan 1970 00:00:00 GMT",
    ] {
        let mut headers = HeaderMap::new();
        headers.append(header::SET_COOKIE, HeaderValue::from_str(gone).unwrap());
        let mut credentials = cookie("s", "old");
        credentials.absorb(&headers);
        assert!(!credentials.has("s"), "{gone}");
    }
}

#[test]
fn stored_credentials_round_trip() {
    let mut credentials = cookie("zpw_sek", "abc=");
    credentials.set("lang", "vi");
    assert_eq!(
        &*Credentials::from_header(&credentials.header()).header(),
        "lang=vi; zpw_sek=abc="
    );
    assert!(!Credentials::from_header("").has(""));
}

#[tokio::test]
async fn a_file_arrives_in_pieces_also_from_another_place() {
    let (url, _) = server().await;
    for path in ["/file", "/moved"] {
        let mut bytes = Vec::new();
        let client = client();
        let status = client.download(url.join(path).unwrap(), |piece, size| {
            assert_eq!(size, Some(300_000));
            bytes.extend_from_slice(piece);
            true
        });
        assert_eq!(status.await, Ok(200));
        assert_eq!(bytes, vec![7; 300_000]);
    }
}

#[tokio::test]
async fn a_download_ends_for_a_reason() {
    let (url, _) = server().await;
    let fetch = async |path: &str, wanted: bool| {
        client()
            .download(url.join(path).unwrap(), |_, _| wanted)
            .await
    };
    assert_eq!(fetch("/missing", true).await, Ok(404));
    assert_eq!(
        fetch("/file", false).await,
        Err(NetError::TooLarge),
        "stopped"
    );
    assert_eq!(fetch("/away", true).await, Err(NetError::BlockedHost));
    assert_eq!(fetch("/loop", true).await, Err(NetError::BlockedHost));
    assert_eq!(fetch("/stalled", true).await, Err(NetError::NoReply));
    let elsewhere = Url::parse("http://example.com/a.jpg").unwrap();
    assert_eq!(
        client().download(elsewhere, |_, _| true).await,
        Err(NetError::BlockedHost)
    );
}

#[tokio::test]
async fn tests_cannot_reach_the_real_service() {
    let real = Url::parse("https://chat.zalo.me/").unwrap();
    let client = client();
    assert!(client.trusts(&real));
    // Refused at once: looking up the name alone would have to wait for something.
    let answer = client.get(real, None).now_or_never();
    assert_eq!(answer.unwrap().unwrap_err(), NetError::Offline);
}
