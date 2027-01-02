//! Keeps an account's messages in step with the server. See docs/protocol/realtime.md.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use im_model::{ConversationId, ErrorCode, MessageKind};
use im_store::{Cursor, IncomingMessage, Store, StoreError};
use im_transport::{
    AuthorizedSession, Backoff, Frame, HttpClient, NetError, Socket, SocketEvent, shape,
};
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, MissedTickBehavior, interval, sleep, sleep_until, timeout};
use tokio_util::sync::CancellationToken;

use crate::calls::{CallNews, call_news};
use crate::content::unfold;
use crate::group_news::group_news;
use crate::parse::{id, number, parse_messages};
use crate::reactions::parse_reactions;
use crate::receipts::{parse_receipts, parse_typing};
use crate::secrets::Secrets;
use crate::transfer::PhoneNews;
use crate::voice::{self, Heard};

const GREETING: u16 = 1;
const OPENED_ELSEWHERE: u16 = 3000;
/// What comes with these is sealed, also where the messages themselves do not say so.
const SEALED: [u16; 8] = [513, 514, 515, 535, 551, 552, 713, 715];
const PUSHED_ASIDE: Duration = Duration::from_secs(60);
const OLD_REACTIONS: [u16; 2] = [610, 611];
const TRANSFER: [u16; 3] = [590, 591, 592];
const HEARTBEAT: (u16, u8) = (2, 1);
const HEARTBEAT_S: i64 = 90;
const CHECK_EVERY: Duration = Duration::from_secs(5);
const PING_AFTER: Duration = Duration::from_secs(30);
const DEAD_AFTER: Duration = Duration::from_secs(75);
/// How much more than expected may pass between two looks at the clock.
const SLEEP_JUMP: Duration = Duration::from_secs(15);
const STABLE_AFTER: Duration = Duration::from_secs(10);
const MAX_PAGES: u32 = 150;
/// The cursor of a queue that has been read and had nothing in it.
const EMPTY: &str = "0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkState {
    Connecting,
    Online,
    Offline {
        retry_at_ms: i64,
    },
    /// The server ended the session. Nothing more happens until the person signs in again.
    Expired,
}

/// An uploaded file has got its address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadyFile {
    pub file_id: String,
    pub url: String,
    /// Of a recording, the form that is best to listen to. Otherwise empty.
    pub best: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RealtimeEvent {
    Link(LinkState),
    /// These conversations changed in the store.
    Stored(Vec<ConversationId>),
    /// Pictures that others have just sent: where they are, small and large.
    Pictures(Vec<String>),
    FileReady(ReadyFile),
    /// Someone is writing: where, and who.
    Typing(Vec<(ConversationId, String)>),
    /// Conversations at the top, silence, labels or marks are not what they were, here or on another device.
    Rearranged,
    /// How long messages stay that have just arrived. It may show that this was changed on another device, which we are
    /// not known to be told otherwise.
    Lifetimes(Vec<(ConversationId, i64)>),
    /// Friends, requests or groups are not what they were.
    Acquainted,
    /// These official accounts were blocked, or let in again, here or on another device.
    Officials {
        ids: Vec<String>,
        refused: bool,
    },
    /// Somewhere a reminder, a note, a poll or a pinned message is not what it was.
    Reminders,
    /// What was said in a voice message that somebody asked about.
    Heard(Heard),
    /// The phone, or the server, says something about a transfer.
    Phone(PhoneNews),
    /// A conversation is encrypted now.
    Sealed,
    Call(CallNews),
}

pub trait Clock: Send + Sync {
    /// Time of day. Unlike a monotonic clock it goes on while the computer sleeps.
    fn wall(&self) -> Duration;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn wall(&self) -> Duration {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
    }
}

/// Frames for the connection, from whoever has them. They wait while there is none.
#[derive(Clone)]
pub struct Outbox {
    /// Who waits for an answer, by the name of the question.
    asked: Arc<Mutex<HashMap<String, oneshot::Sender<Value>>>>,
    sender: mpsc::UnboundedSender<Order>,
    waiting: Arc<tokio::sync::Mutex<mpsc::UnboundedReceiver<Order>>>,
}

type Order = (u16, u8, Value);

impl Default for Outbox {
    fn default() -> Self {
        let (sender, waiting) = mpsc::unbounded_channel();
        Self {
            asked: Arc::default(),
            sender,
            waiting: Arc::new(tokio::sync::Mutex::new(waiting)),
        }
    }
}

impl Outbox {
    pub fn send(&self, cmd: u16, sub: u8, body: Value) {
        let _ = self.sender.send((cmd, sub, body));
    }

    /// Tells the service something without waiting for what it says.
    pub(crate) fn tell(&self, cmd: u16, data: Value) {
        self.send(
            cmd,
            0,
            json!({"reqId": format!("tell_{cmd}"), "data": data}),
        );
    }

    /// Asks the service something and waits for what it says. `Rejected` is a no, whose code is in the log.
    pub async fn ask(
        &self,
        cmd: u16,
        data: Option<Value>,
        patience: Duration,
    ) -> Result<Value, ErrorCode> {
        static NUMBER: AtomicU64 = AtomicU64::new(0);
        let name = format!("req_{cmd}_{}", NUMBER.fetch_add(1, Ordering::Relaxed));
        let (answered, answer) = oneshot::channel();
        self.asked().insert(name.clone(), answered);
        let mut body = json!({"reqId": name});
        if let Some(data) = data {
            body["data"] = data;
        }
        self.send(cmd, 0, body);
        let answer = timeout(patience, answer).await;
        self.asked().remove(&name);
        let body = answer
            .map_err(|_| ErrorCode::Timeout)?
            .map_err(|_| ErrorCode::Internal)?;
        let data = unfold(&body["data"]);
        let codes = [&body["error_code"], &data["err"], &data["data"]["err"]];
        let code = codes.into_iter().filter_map(number).find(|code| *code != 0);
        match code {
            None => Ok(data),
            Some(code) => {
                log::warn!("the service said no to {cmd} with code {code}");
                Err(ErrorCode::Rejected)
            }
        }
    }

    fn asked(&self) -> MutexGuard<'_, HashMap<String, oneshot::Sender<Value>>> {
        self.asked.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether somebody has waited for this.
    fn hear(&self, body: &Value) -> bool {
        let mut asked = self.asked();
        if asked.is_empty() {
            return false;
        }
        let data = unfold(&body["data"]);
        let waits = data["reqId"].as_str().and_then(|name| asked.remove(name));
        waits.is_some_and(|waits| waits.send(body.clone()).is_ok())
    }

    async fn next(&self) -> Order {
        match self.waiting.lock().await.recv().await {
            Some(order) => order,
            None => std::future::pending().await, // Never: we hold a sender ourselves.
        }
    }
}

/// What tests replace.
#[derive(Clone)]
pub struct Settings {
    pub clock: Arc<dyn Clock>,
    /// A number from 0 to 1.
    pub random: Arc<dyn Fn() -> f64 + Send + Sync>,
    pub outbox: Outbox,
    /// Opens what is sealed. Without it, a line says that it cannot be read.
    pub secrets: Option<Secrets>,
}

impl Default for Settings {
    fn default() -> Self {
        let random = || f64::from(getrandom::u32().unwrap_or(0)) / f64::from(u32::MAX);
        Self {
            clock: Arc::new(SystemClock),
            random: Arc::new(random),
            outbox: Outbox::default(),
            secrets: None,
        }
    }
}

/// Runs until cancelled or until the session has expired.
pub async fn run(
    http: HttpClient,
    session: Arc<AuthorizedSession>,
    store: Store,
    events: mpsc::Sender<RealtimeEvent>,
    cancel: CancellationToken,
    settings: Settings,
) {
    let mut link = Link {
        http,
        session,
        store,
        events,
        settings,
        cursors: HashMap::new(),
        unfinished: HashSet::new(),
        requests: 0,
    };
    tokio::select! {
        () = cancel.cancelled() => {}
        () = link.run() => {}
    }
}

struct Link {
    http: HttpClient,
    session: Arc<AuthorizedSession>,
    store: Store,
    events: mpsc::Sender<RealtimeEvent>,
    settings: Settings,
    /// The last id read from each queue, by command and sub-command.
    cursors: HashMap<(u16, u8), String>,
    /// Queues whose first reading was cut short, so that history still follows.
    unfinished: HashSet<(u16, u8)>,
    requests: u64,
}

/// Where the pictures are that others have just sent.
fn pictures(messages: &[IncomingMessage]) -> Vec<String> {
    let fresh = messages
        .iter()
        .filter(|message| message.live && !message.outgoing && message.kind == MessageKind::Photo);
    let places = fresh
        .filter_map(|message| message.attachment.as_ref())
        .flat_map(|file| [&file.thumb, &file.url]);
    let places = places.filter(|place| place.starts_with("http"));
    places.cloned().collect()
}

enum End {
    Lost,
    /// The computer was asleep: the connection is gone, but the network is probably fine.
    Woke,
    /// The same session was opened somewhere else.
    Elsewhere,
    Expired,
}

impl From<NetError> for End {
    fn from(_: NetError) -> Self {
        Self::Lost
    }
}

impl From<StoreError> for End {
    /// Without a saved cursor nothing is lost: the messages come again after reconnecting.
    fn from(_: StoreError) -> Self {
        Self::Lost
    }
}

/// One connection's own state.
struct Connection {
    socket: Socket,
    online_since: Option<Instant>,
    heartbeat: Duration,
    next_heartbeat: Instant,
    /// Queues being read, with the number of pages so far and whether this is the first
    /// time ever, in which case the content is history rather than news.
    pulls: HashMap<(u16, u8), Pull>,
}

struct Pull {
    pages: u32,
    history: bool,
}

impl Link {
    async fn run(&mut self) {
        let mut backoff = Backoff::default();
        let mut loaded = false;
        for attempt in 0.. {
            self.announce(LinkState::Connecting).await;
            if !loaded && let Ok(cursors) = self.store.cursors().await {
                let unfinished = cursors.iter().filter(|c| c.history);
                self.unfinished = unfinished.map(|c| (c.cmd, c.sub)).collect();
                self.cursors = cursors
                    .into_iter()
                    .map(|c| ((c.cmd, c.sub), c.last_id))
                    .collect();
                loaded = true;
            }
            let (end, online) = if loaded {
                self.connect(attempt).await
            } else {
                (End::Lost, None)
            };
            if online.is_some_and(|since| since.elapsed() >= STABLE_AFTER) {
                backoff.reset();
            }
            let wait = match end {
                End::Expired => return self.announce(LinkState::Expired).await,
                End::Woke => Duration::ZERO,
                // Coming back at once would only push the other one aside, and so on for ever.
                End::Elsewhere => PUSHED_ASIDE,
                End::Lost => backoff.next((self.settings.random)()),
            };
            let retry_at_ms = self
                .now_ms()
                .saturating_add(i64::try_from(wait.as_millis()).unwrap_or(0));
            self.announce(LinkState::Offline { retry_at_ms }).await;
            sleep(wait).await;
        }
    }

    /// Returns why the connection ended and since when it had been working.
    async fn connect(&mut self, attempt: usize) -> (End, Option<Instant>) {
        let sockets = &self.session.endpoints.sockets;
        let Some(mut url) = sockets.get(attempt % sockets.len().max(1)).cloned() else {
            return (End::Lost, None);
        };
        url.query_pairs_mut()
            .append_pair("zpw_ver", &self.session.profile.api_version.to_string())
            .append_pair("zpw_type", &self.session.profile.api_type.to_string())
            .append_pair("t", &self.now_ms().to_string());
        let Ok(socket) = self.http.open_socket(url, &self.session.credentials).await else {
            return (End::Lost, None);
        };
        let heartbeat = Duration::from_secs(HEARTBEAT_S.unsigned_abs());
        let mut connection = Connection {
            socket,
            online_since: None,
            heartbeat,
            next_heartbeat: Instant::now() + heartbeat,
            pulls: HashMap::new(),
        };
        let end = self.serve(&mut connection).await.err().unwrap_or(End::Lost);
        (end, connection.online_since)
    }

    async fn serve(&mut self, connection: &mut Connection) -> Result<(), End> {
        let mut check = interval(CHECK_EVERY);
        check.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut heard = Instant::now();
        let mut pinged = heard;
        let mut looked = (self.settings.clock.wall(), heard);
        loop {
            tokio::select! {
                event = connection.socket.next() => {
                    heard = Instant::now();
                    match event? {
                        SocketEvent::Frame(frame) => self.handle(connection, frame).await?,
                        SocketEvent::Alive => {}
                        SocketEvent::Closed(_) => return Err(End::Lost),
                    }
                }
                () = sleep_until(connection.next_heartbeat) => {
                    connection.next_heartbeat += connection.heartbeat;
                    let body = json!({"eventId": self.now_ms()});
                    connection.socket.send(HEARTBEAT.0, HEARTBEAT.1, &body).await?;
                }
                (cmd, sub, body) = self.settings.outbox.next(), if connection.online_since.is_some() => {
                    connection.socket.send(cmd, sub, &body).await?;
                }
                now = check.tick() => {
                    let wall = self.settings.clock.wall();
                    if wall.saturating_sub(looked.0) > (now - looked.1) + SLEEP_JUMP {
                        return Err(End::Woke);
                    }
                    looked = (wall, now);
                    if now - heard >= DEAD_AFTER {
                        return Err(End::Lost);
                    }
                    if now - heard >= PING_AFTER && now - pinged >= PING_AFTER {
                        pinged = now;
                        connection.socket.ping().await?;
                    }
                }
            }
        }
    }

    async fn handle(&mut self, connection: &mut Connection, mut frame: Frame) -> Result<(), End> {
        if SEALED.contains(&frame.cmd) {
            mark_sealed(&mut frame.body);
        }
        if TRANSFER.contains(&frame.cmd) {
            let code = [&frame.body["error_code"], &frame.body["data"]["err"]];
            let code = code.into_iter().filter_map(number).find(|code| *code != 0);
            let news = PhoneNews {
                act: "answer".into(),
                old: false,
                data: json!({"code": code.unwrap_or(0)}),
            };
            // Nobody waits for the answers to the others.
            if frame.cmd == TRANSFER[0] {
                let _ = self.events.send(RealtimeEvent::Phone(news)).await;
            }
            return Ok(());
        }
        if self.settings.outbox.hear(&frame.body) {
            return Ok(());
        }
        if let Some(secrets) = &self.settings.secrets
            && secrets.hear(frame.cmd, &frame.body["data"]).await
        {
            let _ = self.events.send(RealtimeEvent::Sealed).await;
            return Ok(());
        }
        match frame.body.get("error_code").and_then(number).unwrap_or(0) {
            0 => {}
            600 | -102 => return Err(End::Expired),
            code => {
                log::info!("frame {}/{} came with code {code}", frame.cmd, frame.sub);
                return Ok(());
            }
        }
        if frame.cmd == OPENED_ELSEWHERE {
            log::info!("this session was opened somewhere else");
            return Err(End::Elsewhere);
        }
        let data = &frame.body["data"];
        if frame.cmd == GREETING {
            return self.greet(connection, data).await;
        }
        for file in parse_ready_files(data) {
            let _ = self.events.send(RealtimeEvent::FileReady(file)).await;
        }
        for content in controls(data) {
            let old = match content["act_type"].as_str() {
                Some("transfer_sync2") => false,
                Some("transfer_msg" | "syncmsgmb") => true,
                _ => continue,
            };
            let news = PhoneNews {
                act: content["act"].as_str().unwrap_or_default().to_owned(),
                old,
                data: unfold(&content["data"]),
            };
            let _ = self.events.send(RealtimeEvent::Phone(news)).await;
        }
        for (ids, refused) in officials(data) {
            let event = RealtimeEvent::Officials { ids, refused };
            let _ = self.events.send(event).await;
        }
        if tells_of_people(data) {
            let _ = self.events.send(RealtimeEvent::Acquainted).await;
        }
        if tells_of_arranging(data) {
            let _ = self.events.send(RealtimeEvent::Rearranged).await;
        }
        if tells_of_board(data) {
            let _ = self.events.send(RealtimeEvent::Reminders).await;
        }
        for news in parse_calls(data, &self.session.remote_uid, self.now_ms()) {
            let _ = self.events.send(RealtimeEvent::Call(news)).await;
        }
        for heard in controls(data).filter_map(|content| voice::heard(&content)) {
            let _ = self.events.send(RealtimeEvent::Heard(heard)).await;
        }
        let typing = parse_typing(data, &self.session.remote_uid);
        if !typing.is_empty() {
            let _ = self.events.send(RealtimeEvent::Typing(typing)).await;
        }
        let receipts = parse_receipts(frame.cmd, frame.sub, data, &self.session.remote_uid);
        let queue = (frame.cmd, frame.sub);
        let pull = connection.pulls.get_mut(&queue);
        let live = pull.as_ref().is_none_or(|pull| !pull.history);
        let mut messages = parse_messages(data, &self.session.remote_uid, live);
        let new = messages.iter().filter(|m| m.live && m.recalls.is_none());
        let lifetimes: Vec<_> = new
            .map(|m| (m.conversation.clone(), m.lifetime_ms))
            .collect();
        if !lifetimes.is_empty() {
            let _ = self.events.send(RealtimeEvent::Lifetimes(lifetimes)).await;
        }
        messages.extend(self.group_news(data).await);
        if let Some(secrets) = &self.settings.secrets {
            secrets.open_all(&mut messages).await;
        }
        let reactions = parse_reactions(data, &self.session.remote_uid);
        let pictures = pictures(&messages);

        // Only answers to our own requests move a cursor. An empty queue is remembered as well.
        let known = self.cursors.contains_key(&queue);
        let last_id = pull
            .as_ref()
            .and_then(|_| id(&data["lastActionId"]).or_else(|| (!known).then(|| EMPTY.to_owned())));
        let moved = last_id.filter(|last| self.cursors.get(&queue) != Some(last));
        let more = is_true(&data["more"]) && pull.as_ref().is_some_and(|p| p.pages + 1 < MAX_PAGES);
        if pull.is_some() {
            log::info!("queue {}/{}: {}", queue.0, queue.1, shape(data));
        }
        let history = moved.is_some() && more && !live;
        // The end of the first reading is worth saving even if the last page was empty.
        let finished = pull.is_some() && !history && self.unfinished.contains(&queue);
        let moved = moved.or_else(|| self.cursors.get(&queue).filter(|_| finished).cloned());
        if !(messages.is_empty() && reactions.is_empty() && receipts.is_empty()) || moved.is_some()
        {
            let cursor = moved.clone().map(|last_id| Cursor {
                cmd: queue.0,
                sub: queue.1,
                last_id,
                history,
            });
            // The cursor goes with whatever is saved last, so that nothing before it can be lost.
            let mut changed = self.store.apply(messages, None).await?;
            let mut others = self.store.apply_receipts(receipts).await?;
            others.extend(self.store.apply_reactions(reactions, cursor).await?);
            for conversation in others {
                if !changed.contains(&conversation) {
                    changed.push(conversation);
                }
            }
            if !changed.is_empty() {
                let _ = self.events.send(RealtimeEvent::Stored(changed)).await;
            }
            if !pictures.is_empty() {
                let _ = self.events.send(RealtimeEvent::Pictures(pictures)).await;
            }
        }
        if let (Some(pull), Some(last_id)) = (pull, moved) {
            self.cursors.insert(queue, last_id);
            if history {
                self.unfinished.insert(queue);
            } else {
                self.unfinished.remove(&queue);
            }
            pull.pages += 1;
            if more && !finished {
                self.pull(connection, queue).await?;
            } else {
                pull.history = false;
            }
        }
        Ok(())
    }

    /// What was done to groups. Only some of the names come with it.
    async fn group_news(&self, data: &Value) -> Vec<IncomingMessage> {
        let own = &self.session.remote_uid;
        let mut messages = Vec::new();
        for news in controls(data).filter_map(|content| group_news(&content, own)) {
            let mut names = HashMap::new();
            for person in news.nameless() {
                if let Ok(Some(name)) = self.store.name_of(person).await {
                    names.insert(person.clone(), name);
                }
            }
            messages.push(news.into_message(own, &names));
        }
        messages
    }

    async fn greet(&mut self, connection: &mut Connection, data: &Value) -> Result<(), End> {
        if let Some(ms) = number(&data["pingInterval"]) {
            let seconds = (ms / 1000).clamp(30, 150);
            connection.heartbeat = Duration::from_secs(seconds.unsigned_abs());
            connection.next_heartbeat = Instant::now() + connection.heartbeat;
        }
        connection.online_since = Some(Instant::now());
        self.announce(LinkState::Online).await;
        for list in ["qCmds", "ctrl_qCmds"] {
            for entry in data[list].as_array().into_iter().flatten() {
                let cmd = number(&entry["cmd"]).and_then(|n| u16::try_from(n).ok());
                let sub = number(&entry["subCmd"]).and_then(|n| u8::try_from(n).ok());
                let (Some(cmd), sub) = (cmd, sub.unwrap_or(0)) else {
                    continue;
                };
                let queue = (cmd, sub);
                let history =
                    !self.cursors.contains_key(&queue) || self.unfinished.contains(&queue);
                if connection
                    .pulls
                    .insert((cmd, sub), Pull { pages: 0, history })
                    .is_none()
                {
                    self.pull(connection, (cmd, sub)).await?;
                }
            }
        }
        Ok(())
    }

    /// Asks for what follows the queue's cursor, or for its beginning if there is none.
    async fn pull(&mut self, connection: &mut Connection, queue: (u16, u8)) -> Result<(), End> {
        let cursor = self.cursors.get(&queue).filter(|last_id| *last_id != EMPTY);
        // Queues of reactions have a beginning of their own.
        let start = if OLD_REACTIONS.contains(&queue.0) {
            Value::Null
        } else {
            json!(1)
        };
        let body = json!({
            "first": cursor.is_none(),
            "reqId": format!("req_{}", self.requests),
            "lastId": cursor.map_or(start, |last_id| json!(last_id)),
            "preIds": [],
        });
        self.requests += 1;
        Ok(connection.socket.send(queue.0, queue.1, &body).await?)
    }

    async fn announce(&self, state: LinkState) {
        let _ = self.events.send(RealtimeEvent::Link(state)).await;
    }

    fn now_ms(&self) -> i64 {
        i64::try_from(self.settings.clock.wall().as_millis()).unwrap_or(i64::MAX)
    }
}

fn controls(data: &Value) -> impl Iterator<Item = Value> {
    let controls = data["controls"].as_array().into_iter().flatten();
    controls.map(|control| unfold(&control["content"]))
}

/// Those that concern the person with this id now.
fn mark_sealed(body: &mut Value) {
    for list in ["/data/msgs", "/data/groupMsgs"] {
        let entries = body.pointer_mut(list).and_then(Value::as_array_mut);
        for entry in entries
            .into_iter()
            .flatten()
            .filter_map(Value::as_object_mut)
        {
            entry.insert("isE2EE".into(), json!(1));
        }
    }
}

pub fn parse_calls(data: &Value, own_id: &str, now_ms: i64) -> Vec<CallNews> {
    let news = controls(data).filter_map(|content| call_news(&content, own_id, now_ms));
    news.collect()
}

/// See `contract/socket/0601-0.json`.
fn tells_of_arranging(data: &Value) -> bool {
    let kinds = [
        "pinned_convers",
        "mute",
        "label_convers",
        "mark_unread",
        "archived_chat",
        "my_settings",
    ];
    controls(data).any(|content| kinds.iter().any(|kind| content["act_type"] == *kind))
}

/// Reminders, notes, polls and pinned messages. See `contract/socket/0601-0.json`.
fn tells_of_board(data: &Value) -> bool {
    // Whatever happens to a poll comes as a message.
    let mut messages = data["groupMsgs"].as_array().into_iter().flatten();
    messages.any(|message| message["msgType"] == "group.poll")
        || controls(data).any(|content| {
            let act = content["act"].as_str().unwrap_or_default();
            let parts = ["reminder", "_topic", "_board"];
            act.starts_with(PIN) || parts.iter().any(|part| act.contains(part))
        })
}

/// What two people have pinned is said to be about friends, but it is not.
const PIN: &str = "pin_";

/// Which official accounts were blocked, or are not any more. The names are those of the official client.
fn officials(data: &Value) -> Vec<(Vec<String>, bool)> {
    let told = controls(data).filter_map(|content| {
        let refused = match (content["act_type"].as_str()?, content["act"].as_str()?) {
            ("oa", "block") => true,
            ("oa", "unblock") => false,
            _ => return None,
        };
        let data = unfold(&content["data"]);
        let ids = data["uids"].as_array()?.iter().filter_map(id);
        Some((ids.collect(), refused))
    });
    told.collect()
}

/// Changes of what is written on a group's board are none of these.
fn tells_of_people(data: &Value) -> bool {
    const OF_GROUPS: [&str; 10] = [
        "join",
        "leave",
        "remove_member",
        "block_member",
        "update",
        "update_avatar",
        "update_setting",
        "add_admin",
        "remove_admin",
        "new_link",
    ];
    controls(data).any(|content| match content["act_type"].as_str() {
        Some("fr") => !content["act"]
            .as_str()
            .is_some_and(|act| act.starts_with(PIN)),
        Some("group") => OF_GROUPS.iter().any(|act| content["act"] == *act),
        _ => false,
    })
}

/// See "Uploading" in docs/protocol/media.md.
fn parse_ready_files(data: &Value) -> Vec<ReadyFile> {
    let ready = controls(data).filter_map(|content| {
        let data = unfold(&content["data"]);
        let text = |name: &str| data[name].as_str().filter(|text| !text.is_empty());
        let (url, best) = match content["act_type"].as_str()? {
            "file_done" => (text("url").or_else(|| text("fileUrl"))?, ""),
            // The names are numbers for the forms: AMR and AAC.
            "voice_aac_success" => {
                let best = text("6").or_else(|| text("5"))?;
                (text("5").unwrap_or(best), best)
            }
            _ => return None,
        };
        Some(ReadyFile {
            file_id: id(&content["fileId"]).or_else(|| id(&data["fileId"]))?,
            url: url.to_owned(),
            best: best.to_owned(),
        })
    });
    ready.collect()
}

/// `more` comes as a boolean, a number or text.
fn is_true(value: &Value) -> bool {
    match value {
        Value::Bool(value) => *value,
        Value::String(text) if text == "true" => true,
        value => number(value).is_some_and(|n| n != 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocked_official_accounts_are_named() {
        let control = |kind: &str, act: &str, data: Value| json!({"content": {"act_type": kind, "act": act, "data": data}});
        let data = json!({"controls": [
            control("oa", "block", json!({"uids": ["11", 12]})),
            control("oa", "unblock", json!("{\"uids\":[\"13\"]}")),
            control("oa", "other", json!({"uids": ["14"]})),
            control("fr", "block", json!({"uids": ["15"]})),
            control("oa", "block", json!({})),
        ]});
        let expected = [
            (vec!["11".to_owned(), "12".to_owned()], true),
            (vec!["13".to_owned()], false),
        ];
        assert_eq!(officials(&data), expected);
    }
}
