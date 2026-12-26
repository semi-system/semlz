use std::time::Duration;

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use flate2::{Compression, write::GzEncoder};
use futures_util::{SinkExt, StreamExt};
use im_transport::{
    Backoff, Credentials, Frame, FrameCodec, HttpClient, NetError, Socket, SocketEvent,
    encode_frame,
};
use serde_json::{Value, json};
use std::io::Write;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, frame::coding::CloseCode};
use tokio_tungstenite::{WebSocketStream, accept_async};
use url::Url;

fn raw(cmd: u16, sub: u8, body: &Value) -> Vec<u8> {
    encode_frame(cmd, sub, body)
}

fn zipped(body: &Value) -> String {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(body.to_string().as_bytes()).unwrap();
    BASE64.encode(encoder.finish().unwrap())
}

#[test]
fn frame_header_is_little_endian() {
    let bytes = encode_frame(510, 1, &json!({"a": 1}));
    assert_eq!(&bytes[..4], [0x01, 0xfe, 0x01, 0x01]);
    assert_eq!(&bytes[4..], br#"{"a":1}"#);
}

#[test]
fn plain_and_compressed_bodies_decode() {
    let mut codec = FrameCodec::default();
    let inner = json!({"error_code": 0, "data": {"msgs": []}});
    let wanted = Some(Frame {
        cmd: 501,
        sub: 0,
        body: inner.clone(),
    });

    assert_eq!(codec.decode(&raw(501, 0, &inner)), wanted);
    assert_eq!(
        codec.decode(&raw(
            501,
            0,
            &json!({"encrypt": 0, "data": inner.to_string()})
        )),
        wanted
    );
    assert_eq!(
        codec.decode(&raw(501, 0, &json!({"encrypt": 1, "data": zipped(&inner)}))),
        wanted
    );
    let empty = codec.decode(&[1, 2, 0, 1]).unwrap();
    assert_eq!((empty.cmd, empty.sub, empty.body), (2, 1, Value::Null));
}

#[test]
fn key_from_the_first_frame_opens_later_ones_but_not_another_connections() {
    use im_crypto::open_frame;
    // Sealed with key 05×16, iv 03×16, aad 04×16 over {"data":{"x":1}}; checked right here.
    let key = [5; 16];
    let sealed = seal(&key, br#"{"data":{"x":1}}"#);
    assert_eq!(
        open_frame(Some(&key), 3, &sealed).unwrap(),
        br#"{"data":{"x":1}}"#
    );

    let mut codec = FrameCodec::default();
    codec
        .decode(&raw(
            1,
            1,
            &json!({"key": BASE64.encode(key), "encrypt": 0, "data": "{}"}),
        ))
        .unwrap();
    let frame = codec
        .decode(&raw(501, 0, &json!({"encrypt": 3, "data": sealed})))
        .unwrap();
    assert_eq!(frame.body, json!({"data": {"x": 1}}));

    let mut other = FrameCodec::default();
    assert_eq!(
        other.decode(&raw(501, 0, &json!({"encrypt": 3, "data": sealed}))),
        None
    );
}

fn seal(key: &[u8; 16], plain: &[u8]) -> String {
    use aes_gcm::aead::{Aead, KeyInit, Payload, consts::U16};
    let sealed = aes_gcm::AesGcm::<aes::Aes128, U16>::new(key.into())
        .encrypt(
            &[3; 16].into(),
            Payload {
                msg: plain,
                aad: &[4; 16],
            },
        )
        .unwrap();
    BASE64.encode([&[3; 16][..], &[4; 16], &sealed].concat())
}

#[test]
fn unusable_frames_are_skipped() {
    let mut codec = FrameCodec::default();
    for bytes in [
        &b""[..],
        b"\x01\x02",
        b"\x01\x02\x00\x01not json",
        b"\x01\x02\x00\x01[1]",
    ] {
        assert_eq!(codec.decode(bytes), None, "{bytes:?}");
    }
    assert_eq!(
        codec.decode(&raw(501, 0, &json!({"encrypt": 2, "data": "AAAA"}))),
        None
    );
    assert_eq!(
        codec.decode(&raw(501, 0, &json!({"encrypt": 300, "data": "AAAA"}))),
        None
    );
}

fn tests_client() -> HttpClient {
    HttpClient::for_tests("TestAgent/1", Duration::from_secs(5))
}

async fn pair() -> (Socket, WebSocketStream<TcpStream>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!("ws://{}/", listener.local_addr().unwrap())).unwrap();
    let mut credentials = Credentials::default();
    credentials.set("zpw_sek", "abc");
    let client = async { tests_client().open_socket(url, &credentials).await.unwrap() };
    let server = async {
        accept_async(listener.accept().await.unwrap().0)
            .await
            .unwrap()
    };
    tokio::join!(client, server)
}

#[tokio::test]
async fn frames_travel_both_ways_and_noise_is_survived() {
    let (mut socket, mut server) = pair().await;
    server.send(Message::binary(vec![1, 2])).await.unwrap();
    server.send(Message::text("hello")).await.unwrap();
    server
        .send(Message::binary(raw(501, 0, &json!({"data": 1}))))
        .await
        .unwrap();

    assert_eq!(socket.next().await.unwrap(), SocketEvent::Alive);
    assert_eq!(socket.next().await.unwrap(), SocketEvent::Alive);
    let SocketEvent::Frame(frame) = socket.next().await.unwrap() else {
        panic!()
    };
    assert_eq!((frame.cmd, frame.body), (501, json!({"data": 1})));

    socket.send(2, 1, &json!({"eventId": 7})).await.unwrap();
    let sent = server.next().await.unwrap().unwrap().into_data();
    assert_eq!(&sent[..], raw(2, 1, &json!({"eventId": 7})));
}

#[tokio::test]
async fn a_ping_is_answered_and_a_pong_counts_as_alive() {
    let (mut socket, mut server) = pair().await;
    socket.ping().await.unwrap();
    assert!(matches!(
        server.next().await.unwrap().unwrap(),
        Message::Ping(_)
    ));
    server.flush().await.unwrap();
    assert_eq!(socket.next().await.unwrap(), SocketEvent::Alive);
}

#[tokio::test]
async fn closing_reports_the_code() {
    let (mut socket, mut server) = pair().await;
    let reason = CloseFrame {
        code: CloseCode::from(3002),
        reason: "NOT_FOUND_WORKER".into(),
    };
    server.close(Some(reason)).await.unwrap();
    assert_eq!(
        socket.next().await.unwrap(),
        SocketEvent::Closed(Some(3002))
    );

    let (mut socket, server) = pair().await;
    drop(server);
    assert!(matches!(
        socket.next().await,
        Ok(SocketEvent::Closed(None)) | Err(NetError::NoReply)
    ));
}

#[tokio::test]
async fn untrusted_or_unreachable_sockets_fail() {
    let connect = |url: &str| {
        let url = Url::parse(url).unwrap();
        async move {
            HttpClient::new("TestAgent/1")
                .open_socket(url, &Credentials::default())
                .await
                .map(|_| ())
        }
    };
    assert_eq!(
        connect("ws://127.0.0.1:1/").await,
        Err(NetError::BlockedHost)
    );
    assert_eq!(
        connect("wss://example.com/").await,
        Err(NetError::BlockedHost)
    );
    let closed = Url::parse("ws://127.0.0.1:1/").unwrap();
    let result = tests_client()
        .open_socket(closed, &Credentials::default())
        .await;
    assert_eq!(result.map(|_| ()), Err(NetError::Offline));
}

#[test]
fn backoff_doubles_to_thirty_seconds_with_jitter() {
    let mut backoff = Backoff::default();
    let longest: Vec<_> = (0..7).map(|_| backoff.next(1.0).as_secs()).collect();
    assert_eq!(longest, [1, 2, 4, 8, 16, 30, 30]);
    assert_eq!(backoff.next(0.0), Duration::from_secs(15));
    assert_eq!(backoff.next(f64::NAN), Duration::from_secs(15));
    backoff.reset();
    assert_eq!(backoff.next(1.0), Duration::from_secs(1));
}
