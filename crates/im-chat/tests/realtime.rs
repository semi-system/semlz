use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use im_chat::realtime::{Clock, LinkState, RealtimeEvent, Settings, run};
use im_crypto::SessionKey;
use im_model::{ConversationId, ConversationKind};
use im_store::{Cursor, DbKey, Store};
use im_transport::{
    AuthorizedSession, Credentials, DeviceIdentity, Endpoints, HttpClient, SessionProfile,
    encode_frame,
};
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::{Instant, timeout};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{WebSocketStream, accept_async};
use tokio_util::sync::CancellationToken;
use url::Url;

/// Plays the server by hand, one connection at a time.
struct Server(TcpListener);

struct Peer(WebSocketStream<TcpStream>);

impl Server {
    async fn accept(&self) -> Peer {
        loop {
            let (stream, _) = self.0.accept().await.unwrap(); // No timer: it would run ahead of the paused clock.
            stream.set_nodelay(true).unwrap();
            // The client's own timer may run ahead as well while the network is slow. It gives up
            // then and comes again.
            if let Ok(socket) = accept_async(stream).await {
                return Peer(socket);
            }
        }
    }

    async fn accept_nothing_for(&self, time: Duration) {
        assert!(
            timeout(time, self.0.accept()).await.is_err(),
            "an unexpected connection"
        );
    }
}

impl Peer {
    /// The client may have given up already. Whoever waits for its answer will notice.
    async fn send(&mut self, cmd: u16, sub: u8, body: Value) {
        let frame = Message::binary(encode_frame(cmd, sub, &body));
        let _ = self.0.send(frame).await;
    }

    /// The next frame that is not a control message.
    async fn receive(&mut self) -> (u16, u8, Value) {
        self.try_receive().await.expect("the connection ended")
    }

    /// `None` if the client gave up on the connection.
    async fn try_receive(&mut self) -> Option<(u16, u8, Value)> {
        loop {
            let message = timeout(Duration::from_secs(200), self.0.next()).await;
            if let Message::Binary(bytes) = message.expect("silence")?.ok()? {
                let body = serde_json::from_slice(&bytes[4..]).unwrap_or_default();
                return Some((u16::from_le_bytes([bytes[1], bytes[2]]), bytes[3], body));
            }
        }
    }

    async fn greet(&mut self, queues: &[(u16, u8)]) {
        let queues: Vec<_> = queues
            .iter()
            .map(|(cmd, sub)| json!({"cmd": cmd, "subCmd": sub}))
            .collect();
        self.send(1, 1, json!({"error_code": 0, "data": {"qCmds": queues}}))
            .await;
    }
}

struct FakeClock(Mutex<Duration>);

impl Clock for FakeClock {
    /// Wall time: what tokio thinks has passed, plus the time the computer "slept".
    fn wall(&self) -> Duration {
        *self.0.lock().unwrap()
    }
}

struct Client {
    server: Server,
    store: Store,
    session: Arc<AuthorizedSession>,
    clock: Arc<FakeClock>,
    events: mpsc::Receiver<RealtimeEvent>,
    cancel: CancellationToken,
    task: JoinHandle<()>,
    folder: tempfile::TempDir,
    key: DbKey,
}

async fn client() -> Client {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!("ws://{}/", listener.local_addr().unwrap())).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let key = DbKey::random();
    let store = Store::open(&folder.path().join("store.db"), &key).unwrap();
    let session = Arc::new(AuthorizedSession {
        remote_uid: "1000001".into(),
        display_name: String::new(),
        notes_id: None,
        key: SessionKey::from_base64("AAECAwQFBgcICQoLDA0ODw==").unwrap(),
        credentials: Credentials::default(),
        endpoints: Endpoints {
            auth: url.clone(),
            sockets: vec![url],
            services: Default::default(),
        },
        identity: DeviceIdentity {
            device_id: "device-0001".into(),
            first_launch_ms: 1,
        },
        profile: SessionProfile::default(),
    });
    let clock = Arc::new(FakeClock(Mutex::default()));
    let (events, cancel, task) = spawn(&session, &store, &clock);
    Client {
        server: Server(listener),
        store,
        session,
        clock,
        events,
        cancel,
        task,
        folder,
        key,
    }
}

fn spawn(
    session: &Arc<AuthorizedSession>,
    store: &Store,
    clock: &Arc<FakeClock>,
) -> (
    mpsc::Receiver<RealtimeEvent>,
    CancellationToken,
    JoinHandle<()>,
) {
    let (sender, events) = mpsc::channel(64);
    let cancel = CancellationToken::new();
    let settings = Settings {
        clock: clock.clone(),
        random: Arc::new(|| 1.0),
        ..Settings::default()
    };
    let http = HttpClient::for_tests("TestAgent/1", Duration::from_secs(20));
    let task = tokio::spawn(run(
        http,
        session.clone(),
        store.clone(),
        sender,
        cancel.clone(),
        settings,
    ));
    (events, cancel, task)
}

impl Client {
    async fn wait_for(&mut self, wanted: impl Fn(&RealtimeEvent) -> bool) -> RealtimeEvent {
        loop {
            let event = timeout(Duration::from_secs(300), self.events.recv())
                .await
                .expect("no event")
                .unwrap();
            if wanted(&event) {
                return event;
            }
        }
    }

    /// Accepts and greets until the client says that it is online. While the network is slow the simulated clock
    /// runs ahead, so that it gives up on a connection and comes again. Whoever stays with the first one then
    /// waits for ever.
    async fn online(&mut self) -> Peer {
        loop {
            let mut peer = self.server.accept().await;
            peer.greet(&[]).await;
            let settled = |event: &RealtimeEvent| {
                let RealtimeEvent::Link(state) = event else {
                    return false;
                };
                matches!(state, LinkState::Online | LinkState::Offline { .. })
            };
            if self.wait_for(settled).await == RealtimeEvent::Link(LinkState::Online) {
                return peer;
            }
        }
    }

    /// Seconds until the next attempt, as told to the interface. Exact, because the wall clock
    /// stands still, while the simulated one runs ahead whenever real input is slow.
    async fn announced_wait(&mut self) -> i64 {
        let offline =
            |e: &RealtimeEvent| matches!(e, RealtimeEvent::Link(LinkState::Offline { .. }));
        let RealtimeEvent::Link(LinkState::Offline { retry_at_ms }) = self.wait_for(offline).await
        else {
            unreachable!()
        };
        retry_at_ms / 1000
    }

    async fn wait_until_stored(&mut self) -> Vec<ConversationId> {
        let RealtimeEvent::Stored(changed) = self
            .wait_for(|e| matches!(e, RealtimeEvent::Stored(_)))
            .await
        else {
            unreachable!()
        };
        changed
    }
}

fn message(id: u32) -> Value {
    json!({"msgId": id.to_string(), "uidFrom": "7", "idTo": "1000001", "dName": "Ánh", "ts": id, "msgType": "webchat", "content": format!("tin {id}")})
}

fn seven() -> ConversationId {
    ConversationId {
        kind: ConversationKind::Direct,
        remote_id: "7".into(),
    }
}

fn first_pull(request: &Value) {
    assert_eq!(
        (&request["first"], &request["lastId"], &request["preIds"]),
        (&json!(true), &json!(1), &json!([]))
    );
}

#[tokio::test]
async fn pulls_only_listed_queues_and_follows_pages() {
    let mut c = client().await;
    let mut peer = c.server.accept().await;
    peer.greet(&[(510, 1), (511, 2)]).await;
    let (cmd, sub, request) = peer.receive().await;
    assert_eq!((cmd, sub), (510, 1));
    first_pull(&request);
    let (cmd, sub, _) = peer.receive().await;
    assert_eq!((cmd, sub), (511, 2));

    peer.send(
        510,
        1,
        json!({"data": {"msgs": [message(1)], "more": "1", "lastActionId": 50}}),
    )
    .await;
    let (cmd, _, request) = peer.receive().await;
    assert_eq!(
        (cmd, &request["first"], &request["lastId"]),
        (510, &json!(false), &json!("50"))
    );
    peer.send(
        510,
        1,
        json!({"data": {"msgs": [message(2)], "more": 0, "lastActionId": "60"}}),
    )
    .await;
    assert_eq!(c.wait_until_stored().await, [seven()]);
    assert_eq!(c.wait_until_stored().await, [seven()]);

    assert_eq!(c.store.window(&seven(), None, 10).await.unwrap().len(), 2);
    assert_eq!(
        c.store.cursors().await.unwrap(),
        [Cursor {
            cmd: 510,
            sub: 1,
            last_id: "60".into(),
            history: false,
        }]
    );
    let quiet = timeout(Duration::from_millis(100), peer.receive()).await;
    assert!(quiet.is_err(), "nothing more to ask for: {quiet:?}");
}

#[tokio::test]
async fn a_cursor_that_does_not_move_ends_the_paging() {
    let c = client().await;
    let mut peer = c.server.accept().await;
    peer.greet(&[(510, 1)]).await;
    peer.receive().await;
    for _ in 0..2 {
        peer.send(
            510,
            1,
            json!({"data": {"msgs": [], "more": 1, "lastActionId": 50}}),
        )
        .await;
    }
    assert_eq!(peer.receive().await.2["lastId"], "50");
    assert!(
        timeout(Duration::from_millis(100), peer.receive())
            .await
            .is_err()
    );
    // The page was empty, but how far we have read must survive a restart all the same.
    assert_eq!(c.store.cursors().await.unwrap()[0].last_id, "50");
}

#[tokio::test]
async fn resumes_after_a_restart_and_stores_repeats_once() {
    let mut c = client().await;
    let mut peer = c.server.accept().await;
    peer.greet(&[(510, 1)]).await;
    peer.receive().await;
    peer.send(501, 0, json!({"data": {"msgs": [message(1)]}}))
        .await;
    peer.send(
        510,
        1,
        json!({"data": {"msgs": [message(1), message(2)], "more": 0, "lastActionId": 70}}),
    )
    .await;
    c.wait_until_stored().await;
    c.wait_until_stored().await;
    assert_eq!(c.store.window(&seven(), None, 10).await.unwrap().len(), 2);
    c.cancel.cancel();
    c.task.await.unwrap();
    c.store.close().await.unwrap();

    let store = Store::open(&c.folder.path().join("store.db"), &c.key).unwrap();
    let (_events, _cancel, _task) = spawn(&c.session, &store, &c.clock);
    let mut peer = c.server.accept().await;
    peer.greet(&[(510, 1)]).await;
    let request = peer.receive().await.2;
    assert_eq!(
        (&request["first"], &request["lastId"]),
        (&json!(false), &json!("70"))
    );
}

#[tokio::test]
async fn an_expired_session_ends_the_loop() {
    let mut c = client().await;
    let mut peer = c.server.accept().await;
    peer.send(1, 1, json!({"error_code": 600, "error_message": "x"}))
        .await;
    c.wait_for(|e| *e == RealtimeEvent::Link(LinkState::Expired))
        .await;
    timeout(Duration::from_secs(1), &mut c.task)
        .await
        .unwrap()
        .unwrap();
    c.server
        .accept_nothing_for(Duration::from_millis(1500))
        .await;
}

#[tokio::test]
async fn an_unusable_frame_does_not_end_the_connection() {
    let mut c = client().await;
    let mut peer = c.server.accept().await;
    peer.greet(&[]).await;
    peer.0.send(Message::binary(vec![9])).await.unwrap();
    peer.send(9999, 0, json!({"data": {"x": 1}})).await;
    peer.send(501, 0, json!({"error_code": 5, "data": null}))
        .await;
    peer.send(
        521,
        0,
        json!({"data": {"groupMsgs": [{"msgId": "0"}, 5], "msgs": [message(1)]}}),
    )
    .await;
    assert_eq!(c.wait_until_stored().await, [seven()]);
}

#[tokio::test]
async fn what_is_done_elsewhere_is_told_once_and_as_what_it_is() {
    let mut c = client().await;
    let mut peer = c.server.accept().await;
    peer.greet(&[]).await;
    // Names as in `contract/socket/0601-0.json`.
    for (kind, act, wanted) in [
        ("fr", "pin_create", RealtimeEvent::Reminders),
        ("fr", "pin_unpin", RealtimeEvent::Reminders),
        ("group", "new_pin_topic", RealtimeEvent::Reminders),
        ("group", "unpin_topic", RealtimeEvent::Reminders),
        ("group", "update_topic", RealtimeEvent::Reminders),
        ("group", "remove_topic", RealtimeEvent::Reminders),
        ("group", "update_board", RealtimeEvent::Reminders),
        ("group", "remove_board", RealtimeEvent::Reminders),
        ("oneone", "create_reminder11", RealtimeEvent::Reminders),
        ("fr", "add", RealtimeEvent::Acquainted),
        ("group", "join", RealtimeEvent::Acquainted),
        ("mute", "set", RealtimeEvent::Rearranged),
        ("mark_unread", "add", RealtimeEvent::Rearranged),
        ("archived_chat", "update", RealtimeEvent::Rearranged),
        ("my_settings", "update", RealtimeEvent::Rearranged),
    ] {
        let content = json!({"act_type": kind, "act": act, "data": {}});
        let news = json!({"data": {"controls": [{"content": content}]}});
        peer.send(601, 0, news).await;
        // The end of the round.
        let typing = json!({"actions": [{"act_type": "typing", "data": "{\"uid\": \"7\"}"}]});
        peer.send(602, 0, json!({"data": typing})).await;
        let mut told = Vec::new();
        loop {
            let event = c.wait_for(|e| !matches!(e, RealtimeEvent::Link(_))).await;
            if matches!(event, RealtimeEvent::Typing(_)) {
                break;
            }
            told.push(event);
        }
        assert_eq!(told, [wanted], "{kind} {act}");
    }
}

#[tokio::test]
async fn cancel_ends_quickly() {
    let mut c = client().await;
    let mut peer = c.server.accept().await;
    peer.greet(&[]).await;
    c.wait_for(|e| *e == RealtimeEvent::Link(LinkState::Online))
        .await;
    c.cancel.cancel();
    timeout(Duration::from_secs(1), c.task)
        .await
        .unwrap()
        .unwrap();
}

/// From here on time is simulated, so waiting costs nothing.
#[tokio::test(start_paused = true)]
async fn reconnects_later_and_later_and_starts_over_after_a_good_connection() {
    let mut c = client().await;
    let mut waits = Vec::new();
    for _ in 0..7 {
        drop(c.server.accept().await);
        waits.push(c.announced_wait().await);
    }
    assert_eq!(waits, [1, 2, 4, 8, 16, 30, 30]);

    let peer = c.online().await;
    tokio::time::sleep(Duration::from_secs(11)).await;
    drop(peer);
    assert_eq!(c.announced_wait().await, 1);
}

#[tokio::test(start_paused = true)]
async fn heartbeats_follow_the_servers_wish_within_limits() {
    for (greeting, wanted) in [
        (json!({}), 90),
        (json!({"pingInterval": 180_000}), 150),
        (json!({"pingInterval": 60_000}), 60),
        (json!({"pingInterval": 1_000}), 30),
    ] {
        let c = client().await;
        // While real bytes are slow the simulated clock may run past the time after which the client
        // gives up. It comes again, and so does the test.
        let times = loop {
            let mut peer = c.server.accept().await;
            peer.send(1, 1, json!({"error_code": 0, "data": greeting}))
                .await;
            let mut times = Vec::new();
            let mut start = Instant::now();
            while let Some((cmd, sub, body)) = peer.try_receive().await {
                assert_eq!((cmd, sub, body["eventId"].is_i64()), (2, 1, true));
                times.push(start.elapsed().as_secs_f64());
                start = Instant::now();
                if times.len() == 2 {
                    break;
                }
            }
            if times.len() == 2 {
                break times;
            }
        };
        // The simulated clock moves on in steps while real bytes are under way. The limits are
        // at least 30 seconds apart, so half of that still tells them from each other.
        let off = (times[1] - f64::from(wanted)).abs();
        assert!(off < 15.0, "{greeting}: {} instead of {wanted}", times[1]);
        // Two loops at once would share the simulated clock.
        c.cancel.cancel();
        c.task.await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn a_silent_connection_is_replaced() {
    let c = client().await;
    // While real bytes are slow the simulated clock moves on, so what was heard last may be older than the greeting
    // looks from here.
    let start = Instant::now();
    let mut peer = c.server.accept().await;
    peer.greet(&[]).await;
    // The peer is kept but never read, so pings go unanswered.
    c.server.accept().await;
    let waited = start.elapsed().as_secs();
    assert!((75..=220).contains(&waited), "{waited} s");
    drop(peer);
}

#[tokio::test(start_paused = true)]
async fn waking_from_sleep_reconnects_at_once() {
    let c = client().await;
    let mut peer = c.server.accept().await;
    peer.greet(&[]).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    *c.clock.0.lock().unwrap() += Duration::from_secs(3600);
    // Well before the 75 seconds after which silence alone would have ended it.
    let start = Instant::now();
    c.server.accept().await;
    assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
}

#[tokio::test]
async fn an_empty_queue_counts_as_read_so_that_later_messages_are_news() {
    let mut c = client().await;
    let mut peer = c.server.accept().await;
    peer.greet(&[(510, 1)]).await;
    peer.receive().await;
    peer.send(510, 1, json!({"data": {"msgs": [], "more": 0}}))
        .await;
    peer.send(501, 0, json!({"data": {"msgs": [message(1)]}}))
        .await;
    c.wait_until_stored().await;
    drop(peer);

    let mut peer = c.server.accept().await;
    peer.greet(&[(510, 1)]).await;
    first_pull(&peer.receive().await.2);
    peer.send(
        510,
        1,
        json!({"data": {"msgs": [message(1), message(2)], "more": 0, "lastActionId": 7}}),
    )
    .await;
    c.wait_until_stored().await;
    assert_eq!(c.store.conversations().await.unwrap()[0].unread, 2);
}

#[tokio::test]
async fn what_comes_sealed_is_never_shown_as_words() {
    let mut c = client().await;
    let mut peer = c.server.accept().await;
    peer.greet(&[]).await;
    // Nothing in the message itself says so.
    peer.send(551, 0, json!({"data": {"msgs": [message(1)]}}))
        .await;
    c.wait_until_stored().await;
    peer.send(501, 0, json!({"data": {"msgs": [message(2)]}}))
        .await;
    c.wait_until_stored().await;
    let rows = c.store.window(&seven(), None, 10).await.unwrap();
    let bodies: Vec<_> = rows.iter().map(|row| &*row.body).collect();
    assert_eq!(bodies, [im_model::END_TO_END, "tin 2"]);
}

#[tokio::test(start_paused = true)]
async fn whoever_is_pushed_aside_does_not_push_back_at_once() {
    let mut c = client().await;
    // On a busy computer the simulated clock runs ahead, and the connection is given up before the news is there.
    for _ in 0..20 {
        let mut peer = c.online().await;
        // The same session was opened somewhere else.
        let news = json!({"error_code": 0, "data": {"err": -1, "message": "x"}});
        peer.send(3000, 0, news).await;
        let wait = c.announced_wait().await;
        if wait == 60 {
            c.server.accept().await;
            return;
        }
        assert!(wait < 60, "{wait}");
    }
    panic!("it never waited for long");
}
