//! Serves everything in docs/protocol to any number of invented users, and remembers who asked
//! for what. Runs on threads of its own, so tests need no async code.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{DefaultBodyLimit, OriginalUri, Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Form, Json, Router};
use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use im_crypto::{RequestCipher, SessionKey, seal_password, sign};
use im_transport::{HttpClient, encode_frame};
use serde_json::{Value, json};
use tokio::net::{TcpListener, UdpSocket};
use tokio::runtime::Runtime;
use tokio::sync::mpsc;
use url::Url;

mod calls;
mod phone;
mod releases;
mod restore;
mod sealed;
pub use calls::FakeRelay;
pub use phone::PhoneSays;
pub use restore::Restored;

/// Looks like a code but cannot be read.
const CODE: &str = "iVBORw0KGgoAAAANSUhEUgAAAB0AAAAdAQAAAAB+6FqiAAAAnElEQVR42gGRAG7/AAH7FAACfN758ABFKG0QAgCnUAAEADDmAAQ4KU3gAAGR9AAA/85H+AMfNg7hAxb6MF4CGYLf0AI9+Rl4AIrN/fgEEAwiUQSl8eD5AkIZFQgB+Dor2wAOuPpgAOpS/6ADGQ2+cgLF/OLIAP83s+AAAYcCoAN97AFsAEU1rzgEAP1PAQIANU4IAjgTwiAAAdwVeNwMM97JIE09AAAAAElFTkSuQmCC";

type Params = BTreeMap<String, String>;

pub struct TestServer {
    shared: Arc<Shared>,
    // Dropping it ends every connection.
    _runtime: Runtime,
}

struct Shared {
    url: Url,
    state: Mutex<Inner>,
    relay: Arc<FakeRelay>,
}

#[derive(Default)]
struct Inner {
    keys: sealed::KeysThere,
    users: HashMap<String, User>,
    /// Who will scan the next code; codes wait until someone does.
    scanning: Option<String>,
    declining: bool,
    /// Whoever has scanned a code does not confirm it.
    hesitating: bool,
    /// Nobody can be reached.
    is_away: bool,
    /// Whether the next scan is answered with another code.
    changing: bool,
    /// What has to be read in a picture by whoever signs in with a password.
    letters: Option<String>,
    requests: Vec<Request>,
    devices: HashMap<String, String>,
    files: HashMap<String, Vec<u8>>,
    /// How often each file was asked for.
    reads: HashMap<String, usize>,
    next_id: u64,
}

struct Group {
    id: String,
    name: String,
    /// Ids and names.
    members: Vec<(String, String)>,
    owner: String,
    deputies: Vec<String>,
    settings: Value,
    link: String,
    /// Those who want to join: ids and names.
    waiting: Vec<(String, String)>,
    blocked: Vec<(String, String)>,
    avatar: String,
    /// As in `contract/http/group_board/board.list.json`.
    board: Vec<Value>,
}

#[derive(Default)]
struct User {
    name: String,
    friends: Vec<(String, String)>,
    /// Of all friends, or empty.
    avatar: String,
    /// If it is another one.
    large_avatar: Option<String>,
    groups: Vec<Group>,
    /// Groups that someone else has a link to, and whether joining needs a yes.
    offered: Vec<(Group, bool)>,
    /// The groups others want the user in, who that is, whether someone there has to agree, and whether we wait for it.
    invited: Vec<(Group, String, bool, bool)>,
    phone: Option<phone::Phone>,
    restore: restore::Restore,
    /// Phone number and password.
    password: Option<(String, String)>,
    sockets: Vec<mpsc::UnboundedSender<Message>>,
    connected: usize,
    pulled: usize,
    expired: bool,
    refuse: Option<i64>,
    delay: Duration,
    drop_replies: bool,
    swallow: bool,
    hold_info: Duration,
    /// Whether the notice that a file is ready is held back.
    hold_files: bool,
    held: Vec<Value>,
    preload: bool,
    refuse_sockets: bool,
    /// As the service writes them: `u` or `g` and the id.
    pinned: Vec<String>,
    /// By `muteType`.
    muted: Vec<(i64, Value)>,
    labels: String,
    /// People who are no friends: id, name and phone number.
    strangers: Vec<(String, String, String)>,
    /// When friends were here last, in ms.
    seen: HashMap<String, i64>,
    /// Ids and addresses of the pictures that the user has shown, the present one first.
    own_pictures: Vec<(String, String)>,
    /// Says that the words about ourselves were taken, and drops them.
    drops_words: bool,
    /// Requests by others and by us: id and words.
    received: Vec<(String, String)>,
    asked_friends: Vec<(String, String)>,
    /// Ids of strangers whom the service thinks the user may know.
    suggested: Vec<String>,
    blocked: Vec<String>,
    aliases: Vec<(String, String)>,
    /// By the list they are in, with the time.
    marked: Vec<(String, String, i64)>,
    /// What was changed of `contract/http/auth/setting.me.json`.
    settings: serde_json::Map<String, Value>,
    refuses_calls: bool,
    /// The answer to signing in does not tell the name.
    is_nameless: bool,
    /// Whether conversations have two boxes, and those in the second one, as in
    /// `contract/http/label/archivedchat.list.json`.
    two_boxes: bool,
    aside: Vec<Value>,
    /// What was sent to groups, the oldest first.
    shelf: Vec<Value>,
    /// Prepared texts, and how many there have ever been.
    quick: (Vec<Value>, usize),
    /// Our own profile: birthday, gender, words and picture.
    own: (String, i64, String, String),
    /// The digits as they are sent, and the conversations behind them.
    hidden_pin: Value,
    hidden: Vec<Value>,
    /// As in `contract/http/conversation/conv.autodelete.getConvers.json`.
    lifetimes: Vec<Value>,
    /// What is made out in recordings.
    words: Option<String>,
    asked: usize,
    /// As in `contract/http/group_board/board.oneone.list.json`.
    reminders: Vec<Value>,
    /// With the group or the person they are for, as in `contract/http/friend_board`.
    in_sight: Vec<(String, Value)>,
    cut_after_first_page: bool,
    /// Everything kept for a client that reads its queue.
    queue: Vec<Value>,
}

impl User {
    /// Sends a frame to every open connection.
    fn tell(&mut self, cmd: u16, data: &Value) {
        let frame = encode_frame(cmd, 0, &json!({"error_code": 0, "data": data}));
        self.sockets
            .retain(|socket| socket.send(Message::binary(frame.clone())).is_ok());
    }
}

/// One request of a signed-in user.
#[derive(Clone, Debug)]
pub struct Request {
    pub path: String,
    /// Whose cookie came with it.
    pub cookie_user: String,
    /// Whose device it names, if any.
    pub payload_user: Option<String>,
    pub body: Value,
}

impl TestServer {
    /// # Panics
    /// If no local port can be opened.
    pub fn start() -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let listener = runtime.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
        let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
        let shared = Arc::new(Shared {
            url,
            state: Mutex::default(),
            relay: Arc::default(),
        });
        let relay = runtime.block_on(UdpSocket::bind("127.0.0.1:0")).unwrap();
        shared.relay.is_at(relay.local_addr().unwrap());
        runtime.spawn(shared.relay.clone().run(relay));
        let catalog = json!([{"id": 11, "name": "Gấu vui vẻ"}, {"id": 12, "name": "Mèo lười"}, {"id": 13, "name": "Thỏ"}]);
        let files = [("catalog".to_owned(), catalog.to_string().into_bytes())];
        shared.lock().files = files.into();
        let app = Router::new()
            .route("/", get(socket))
            .route("/api/login/reqqr", get(request_code))
            .route("/api/login/loginByPasswv2", post(by_password))
            .route("/api/login/getCaptcha", get(picture_of_letters))
            .route("/api/register/verifyPhone", get(number_of_whoever_forgot))
            .route(
                "/api/register/validateActiveCode",
                get(code_of_whoever_forgot),
            )
            .route("/api/login/loginByResetPwd", get(new_password))
            .route("/scan", get(scan))
            .route("/confirm", get(confirm))
            .route("/api/login/getLoginInfo", get(login_info))
            .route("/files/{name}", get(file))
            .route("/releases/latest", get(releases::latest))
            .route("/releases/download/{tag}/{name}", get(releases::package))
            .fallback(service)
            .layer(DefaultBodyLimit::disable())
            .with_state(shared.clone());
        runtime.spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            shared,
            _runtime: runtime,
        }
    }

    /// A client that accepts this server's address.
    pub fn client(&self) -> HttpClient {
        HttpClient::for_tests("TestAgent/1", Duration::from_secs(5))
    }

    pub fn url(&self) -> Url {
        self.shared.url.clone()
    }

    pub fn add_user(&self, uid: &str, name: &str, friends: &[(&str, &str)]) {
        let friends = friends
            .iter()
            .map(|(uid, name)| ((*uid).into(), (*name).into()))
            .collect();
        let user = User {
            name: name.into(),
            friends,
            ..User::default()
        };
        self.shared.lock().users.insert(uid.into(), user);
    }

    /// The user scans whatever code is shown now or next, and confirms.
    pub fn scan_as(&self, uid: &str) {
        self.shared.lock().scanning = Some(uid.into());
    }

    /// Whoever looks at a code from now on refuses it.
    pub fn decline_codes(&self, decline: bool) {
        self.shared.lock().declining = decline;
    }

    /// Whoever scans a code from now on does not confirm it.
    pub fn hesitate(&self, hesitate: bool) {
        self.shared.lock().hesitating = hesitate;
    }

    /// The next scan is answered with another code, without a picture, that has to be scanned too.
    pub fn change_code(&self) {
        self.shared.lock().changing = true;
    }

    /// Lets the user sign in without a code. Other passwords are refused with code 18017.
    pub fn set_password(&self, uid: &str, phone: &str, password: &str) {
        let mut state = self.shared.lock();
        let user = state.users.get_mut(uid).unwrap();
        user.password = Some((phone.into(), password.into()));
    }

    /// Someone writes to the user. Returns the message's id.
    pub fn push(&self, uid: &str, from: &str, text: &str) -> String {
        self.push_other(uid, from, "webchat", json!(text))
    }

    pub fn add_group(&self, uid: &str, group: &str, name: &str, members: &[(&str, &str)]) {
        let mut state = self.shared.lock();
        let user = state.users.get_mut(uid).unwrap();
        let ourselves = (uid.to_owned(), user.name.clone());
        let entry = new_group(group, name, uid, ourselves, members);
        user.groups.push(entry);
    }

    /// Makes someone else the owner of a group, and says who helps them.
    pub fn set_owner(&self, uid: &str, group: &str, owner: &str, deputies: &[&str]) {
        self.change_group(uid, group, |group| {
            group.owner = owner.into();
            group.deputies = deputies.iter().map(|id| (*id).into()).collect();
        });
    }

    /// What the phone of the user says when it is asked for its messages, and what it has: whose
    /// conversation, from whom, when, and the text.
    pub fn set_phone(&self, uid: &str, says: PhoneSays, written: &[(&str, &str, i64, &str)]) {
        let mut state = self.shared.lock();
        let user = state.users.get_mut(uid).unwrap();
        user.phone = Some(phone::Phone::new(says, written));
    }

    /// What the phone of the user has restored from a backup, if there was one.
    pub fn restored(&self, uid: &str) -> Option<Restored> {
        self.shared.lock().users[uid].restore.restored.clone()
    }

    /// The service takes no backup of this user.
    pub fn refuse_backups(&self, uid: &str) {
        let mut state = self.shared.lock();
        state.users.get_mut(uid).unwrap().restore.refuses = true;
    }

    /// Someone wants to join a group.
    pub fn knock(&self, uid: &str, group: &str, id: &str, name: &str) {
        self.change_group(uid, group, |group| {
            group.waiting.push((id.into(), name.into()));
        });
    }

    fn change_group(&self, uid: &str, id: &str, change: impl FnOnce(&mut Group)) {
        let mut state = self.shared.lock();
        let user = state.users.get_mut(uid).unwrap();
        change(user.groups.iter_mut().find(|group| group.id == id).unwrap());
        tell_of_group(user, id, "update");
    }

    /// A group that the user can join with this link.
    pub fn offer_group(&self, uid: &str, link: &str, group: &str, name: &str, approval: bool) {
        let owner = ("7".to_owned(), "Hoa".to_owned());
        let mut entry = new_group(group, name, "7", owner, &[]);
        entry.link = link.into();
        entry.settings["joinAppr"] = json!(u8::from(approval));
        let mut state = self.shared.lock();
        let user = state.users.get_mut(uid).unwrap();
        user.offered.push((entry, approval));
    }

    /// Someone wants the user in a group.
    pub fn invite(&self, uid: &str, group: &str, name: &str, by: &str, approval: bool) {
        let owner = ("7".to_owned(), by.to_owned());
        let entry = new_group(group, name, "7", owner, &[]);
        let mut state = self.shared.lock();
        let user = state.users.get_mut(uid).unwrap();
        user.invited.push((entry, by.into(), approval, false));
    }

    /// Someone the user can find by a phone number.
    pub fn add_stranger(&self, uid: &str, id: &str, name: &str, phone: &str) {
        let mut state = self.shared.lock();
        let user = state.users.get_mut(uid).unwrap();
        user.strangers.push((id.into(), name.into(), phone.into()));
    }
    /// From the next question on, the service thinks that they know each other.
    pub fn suggest(&self, uid: &str, stranger: &str) {
        let mut state = self.shared.lock();
        let user = state.users.get_mut(uid).unwrap();
        user.suggested.push(stranger.into());
    }

    /// One of the strangers wants to become a friend.
    pub fn ask_friend(&self, uid: &str, id: &str, words: &str) {
        let mut state = self.shared.lock();
        let user = state.users.get_mut(uid).unwrap();
        user.received.push((id.into(), words.into()));
        let data = json!({"fromUid": id, "toUid": uid, "message": words}).to_string();
        user.tell(
            601,
            &json!({"controls": [{"content": {"act_type": "fr", "act": "req_v2", "data": data}}]}),
        );
    }

    /// `labels` as in `contract/http/label/convlabel.get.json`.
    pub fn set_labels(&self, uid: &str, labels: &Value) {
        let mut state = self.shared.lock();
        state.users.get_mut(uid).unwrap().labels = labels.to_string();
    }

    /// The service has kept something that was sent to a group, as in
    /// `contract/http/media_store/mediastore.list.json`. Returns the id of its message.
    pub fn shelve(&self, uid: &str, group: &str, kind: &str, name: &str, url: &str) -> String {
        let mut state = self.shared.lock();
        let shelf = &mut state.users.get_mut(uid).unwrap().shelf;
        let n = i64::try_from(shelf.len()).unwrap() + 1;
        let (title, place) = if kind == "file" {
            ("file_name", 500 + n)
        } else {
            ("title", 600 + n)
        };
        shelf.push(json!({"id": n, "type": kind, "group_id": group, "src_url": url, "thumb_url": "", title: name, "file_size": 1024, "checksum": "",
            "created_time": 1_600_000_000_000_i64 + n, "owner_id": "8", "owner_name": "Chi", "global_msg_id": place, "client_msg_id": place}));
        place.to_string()
    }

    /// Someone writes in a group of the user.
    pub fn push_in_group(&self, uid: &str, group: &str, from: &str, text: &str) {
        let entry = json!({"msgType": "webchat", "content": text});
        self.shared.lock().deliver(uid, from, group, entry);
    }

    /// Gives all friends of the user this picture.
    /// The same picture as large as there is.
    pub fn see_last(&self, uid: &str, friend: &str, ms: i64) {
        let mut inner = self.shared.lock();
        let user = inner.users.get_mut(uid).unwrap();
        user.seen.insert(friend.into(), ms);
    }

    /// The user takes one more picture of themselves, on another device.
    pub fn add_own_picture(&self, uid: &str, id: &str, url: &str) {
        let mut inner = self.shared.lock();
        let user = inner.users.get_mut(uid).unwrap();
        user.own_pictures.insert(0, (id.into(), url.into()));
        user.own.3 = url.into();
    }

    /// Whoever signs in with a password has to read these in a picture.
    pub fn ask_for_letters(&self, letters: &str) {
        self.shared.lock().letters = Some(letters.into());
    }

    pub fn drop_words(&self, uid: &str) {
        self.shared.lock().users.get_mut(uid).unwrap().drops_words = true;
    }

    pub fn set_large_avatar(&self, uid: &str, url: &str) {
        let mut state = self.shared.lock();
        state.users.get_mut(uid).unwrap().large_avatar = Some(url.into());
    }

    /// The name of the user is only told to who asks for their profile.
    pub fn hide_name_at_login(&self, uid: &str) {
        self.shared.lock().users.get_mut(uid).unwrap().is_nameless = true;
    }

    pub fn set_avatar(&self, uid: &str, url: &str) {
        self.shared.lock().users.get_mut(uid).unwrap().avatar = url.into();
    }

    /// Offers a file to everyone. Returns its address.
    pub fn put_file(&self, name: &str, bytes: Vec<u8>) -> String {
        self.shared.lock().files.insert(name.into(), bytes);
        self.shared.at(&format!("files/{name}"))
    }

    pub fn file_reads(&self, name: &str) -> usize {
        self.shared.lock().reads.get(name).copied().unwrap_or(0)
    }

    /// Everything that somebody has uploaded, as it lies here.
    pub fn files(&self) -> Vec<Vec<u8>> {
        self.shared.lock().files.values().cloned().collect()
    }

    /// Someone sends the user anything at all. Returns the message's id.
    pub fn push_other(&self, uid: &str, from: &str, kind: &str, content: Value) -> String {
        let entry = json!({"msgType": kind, "content": content});
        self.shared.lock().deliver(uid, from, uid, entry)
    }

    /// Someone sends anything at all to a group of the user.
    pub fn push_to_group(&self, uid: &str, group: &str, from: &str, kind: &str, content: Value) {
        let entry = json!({"msgType": kind, "content": content});
        self.shared.lock().deliver(uid, from, group, entry);
    }

    /// Someone sends a text that goes away after so many ms from now.
    pub fn push_passing(&self, uid: &str, from: &str, text: &str, lifetime_ms: u64) {
        let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis();
        let entry = json!({"msgType": "webchat", "content": text, "ttl": lifetime_ms,
            "ts": u64::try_from(now).unwrap()});
        self.shared.lock().deliver(uid, from, uid, entry);
    }

    /// How long the texts of the user are meant to stay.
    pub fn sent_lifetimes(&self, uid: &str) -> Vec<i64> {
        let requests = self.requests();
        let sent = requests
            .iter()
            .filter(|r| r.cookie_user == uid && r.path == "/api/message/sms");
        sent.map(|r| r.body["ttl"].as_i64().unwrap()).collect()
    }

    /// Someone reacts to a message, or takes that back if `icon` is empty.
    pub fn react(&self, uid: &str, from: &str, message: &str, icon: &str) {
        let mut state = self.shared.lock();
        let content = json!({"rMsg": [{"gMsgID": message.parse::<u64>().unwrap()}], "rIcon": icon,
            "rType": if icon.is_empty() { -1 } else { 1 }});
        state.deliver_reaction(uid, from, uid, &content.to_string());
    }

    /// Someone takes back a message they wrote to the user.
    pub fn recall(&self, uid: &str, from: &str, message: &str) {
        let mut state = self.shared.lock();
        state.next_id += 1;
        let event = json!({
            "msgId": (500_000 + state.next_id).to_string(), "cliMsgId": state.next_id, "uidFrom": from,
            "idTo": uid, "dName": "", "ts": 1_766_700_000_000_u64 + state.next_id, "msgType": "chat.undo",
            "content": {"globalMsgId": message.parse::<u64>().unwrap(), "cliMsgId": 0},
        });
        let user = state.users.get_mut(uid).unwrap();
        user.queue.push(event.clone());
        user.tell(501, &json!({"msgs": [event]}));
    }

    /// Someone has seen the user's messages up to this one.
    pub fn see(&self, uid: &str, from: &str, message: &str) {
        let seen =
            json!({"seens": [{"uidFrom": from, "idTo": uid, "msgId": "0", "realMsgId": message}]});
        self.shared
            .lock()
            .users
            .get_mut(uid)
            .unwrap()
            .tell(502, &seen);
    }

    /// These have seen everything in the group up to this message.
    pub fn see_in_group(&self, uid: &str, group: &str, people: &[&str], message: &str) {
        let seen =
            json!({"groupSeens": [{"groupId": group, "msgId": message, "seenUids": people}]});
        self.shared
            .lock()
            .users
            .get_mut(uid)
            .unwrap()
            .tell(522, &seen);
    }

    /// The user changes how the conversations are arranged on another device: `path` and `body` as sent
    /// there, and `kind` as in `contract/socket/0601-0.json`.
    pub fn arrange_elsewhere(&self, uid: &str, path: &str, body: &Value, kind: &str) {
        let mut state = self.shared.lock();
        let user = state.users.get_mut(uid).unwrap();
        arrange(user, path, body).unwrap();
        let content = json!({"act_type": kind, "act": "update", "data": null});
        user.tell(601, &json!({"controls": [{"content": content}]}));
    }

    /// The user, or whoever they talk to, makes a reminder on another device.
    pub fn remind_elsewhere(&self, uid: &str, with: &str, title: &str, start_ms: i64) {
        let mut state = self.shared.lock();
        let user = state.users.get_mut(uid).unwrap();
        let reminder = json!({"toUid": with, "startTime": start_ms, "params": {"title": title}, "creatorUid": with});
        let body = json!({"objectData": reminder.to_string()});
        remind(user, "/api/board/oneone/create", &body).unwrap();
        let content = json!({"act_type": "oneone", "act": "create_reminder11", "data": null});
        user.tell(601, &json!({"controls": [{"content": content}]}));
    }

    /// Someone in the group pins a message with this number.
    pub fn pin_elsewhere(&self, uid: &str, group: &str, message: &str, title: &str) {
        let mut state = self.shared.lock();
        let user = state.users.get_mut(uid).unwrap();
        let about = json!({"global_msg_id": message, "client_msg_id": "1", "msg_type": 1,
            "senderUid": uid, "senderName": "", "title": title});
        let body = json!({"grid": group, "type": 2, "params": about.to_string()});
        keep_in_sight(user, "1000009", "/api/board/topic/createv2", &body).unwrap();
        tell_of_group(user, group, "new_pin_topic");
    }

    /// What the service makes out in every recording from now on, or that it cannot.
    pub fn say(&self, uid: &str, words: Option<&str>) {
        let mut state = self.shared.lock();
        state.users.get_mut(uid).unwrap().words = words.map(Into::into);
    }

    /// Someone is writing to the user, or in this group.
    pub fn write_slowly(&self, uid: &str, from: &str, group: Option<&str>) {
        let who = json!({"uid": from, "gid": group}).to_string();
        let typing = json!({"actions": [{"act_type": "typing", "data": who}]});
        self.shared
            .lock()
            .users
            .get_mut(uid)
            .unwrap()
            .tell(602, &typing);
    }

    pub fn expire(&self, uid: &str) {
        let mut state = self.shared.lock();
        let user = state.users.get_mut(uid).unwrap();
        user.expired = true;
        let frame = encode_frame(601, 0, &json!({"error_code": 600}));
        user.sockets
            .retain(|socket| socket.send(Message::binary(frame.clone())).is_ok());
    }

    /// Lets the user sign in again.
    pub fn renew(&self, uid: &str) {
        self.shared.lock().users.get_mut(uid).unwrap().expired = false;
    }

    /// The id of the message that came last.
    pub fn last_message(&self) -> String {
        (500_000 + self.shared.lock().next_id).to_string()
    }

    pub fn drop_sockets(&self, uid: &str) {
        self.shared
            .lock()
            .users
            .get_mut(uid)
            .unwrap()
            .sockets
            .clear();
    }

    pub fn delay_replies(&self, uid: &str, delay: Duration) {
        self.shared.lock().users.get_mut(uid).unwrap().delay = delay;
    }

    /// Messages are accepted and delivered, but the answer never says so.
    pub fn lose_replies(&self, uid: &str, lose: bool) {
        self.shared.lock().users.get_mut(uid).unwrap().drop_replies = lose;
    }

    /// Messages vanish without a trace or an answer.
    pub fn swallow_messages(&self, uid: &str, swallow: bool) {
        self.shared.lock().users.get_mut(uid).unwrap().swallow = swallow;
    }

    /// Asking for the session's details takes this long.
    pub fn hold_info(&self, uid: &str, delay: Duration) {
        self.shared.lock().users.get_mut(uid).unwrap().hold_info = delay;
    }

    /// Uploaded files get their address only once this is turned off again.
    pub fn hold_files(&self, uid: &str, hold: bool) {
        let mut state = self.shared.lock();
        let user = state.users.get_mut(uid).unwrap();
        user.hold_files = hold;
        if !hold {
            for notice in std::mem::take(&mut user.held) {
                user.tell(601, &notice);
            }
        }
    }

    /// Whether the newest message is also offered before the queue is read.
    pub fn preload(&self, uid: &str, on: bool) {
        self.shared.lock().users.get_mut(uid).unwrap().preload = on;
    }

    /// As without a network.
    pub fn go_away(&self, away: bool) {
        self.shared.lock().is_away = away;
    }

    pub fn refuse_sockets(&self, uid: &str, on: bool) {
        self.shared
            .lock()
            .users
            .get_mut(uid)
            .unwrap()
            .refuse_sockets = on;
    }

    /// The next connection breaks before the second page of the queue.
    pub fn cut_after_first_page(&self, uid: &str) {
        let mut state = self.shared.lock();
        state.users.get_mut(uid).unwrap().cut_after_first_page = true;
    }

    pub fn refuse_messages(&self, uid: &str, code: Option<i64>) {
        self.shared.lock().users.get_mut(uid).unwrap().refuse = code;
    }

    /// How often the user's client has connected so far.
    pub fn connections_made(&self, uid: &str) -> usize {
        self.shared.lock().users[uid].connected
    }

    /// How often the user's client has asked for its queue.
    pub fn queue_reads(&self, uid: &str) -> usize {
        self.shared.lock().users[uid].pulled
    }

    pub fn open_sockets(&self, uid: &str) -> usize {
        let mut state = self.shared.lock();
        let sockets = &mut state.users.get_mut(uid).unwrap().sockets;
        sockets.retain(|socket| !socket.is_closed());
        sockets.len()
    }

    pub fn requests(&self) -> Vec<Request> {
        self.shared.lock().requests.clone()
    }

    pub fn sent_by(&self, uid: &str) -> Vec<String> {
        let requests = self.requests();
        let sent = requests
            .iter()
            .filter(|r| r.cookie_user == uid && r.path == "/api/message/sms");
        sent.map(|r| r.body["message"].as_str().unwrap().to_owned())
            .collect()
    }

    pub fn devices(&self) -> Vec<String> {
        self.shared.lock().devices.keys().cloned().collect()
    }

    /// The devices that have signed in as this user, oldest first and without repeats.
    pub fn devices_of(&self, uid: &str) -> usize {
        self.shared
            .lock()
            .devices
            .values()
            .filter(|user| *user == uid)
            .count()
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.state.lock().unwrap()
    }

    fn at(&self, path: &str) -> String {
        self.url.join(path).unwrap().to_string()
    }
}

impl Inner {
    /// Stores a message in `owner`'s queue and sends it to their open sockets.
    fn deliver(&mut self, owner: &str, from: &str, to: &str, entry: Value) -> String {
        self.next_id += 1;
        let id = (500_000 + self.next_id).to_string();
        let user = self.users.get_mut(owner).unwrap();
        let name = user
            .friends
            .iter()
            .find(|(uid, _)| uid == from)
            .map_or("", |(_, name)| name);
        let mut message = json!({
            "msgId": id, "cliMsgId": self.next_id, "uidFrom": from, "idTo": to,
            "dName": name, "ts": 1_766_700_000_000_u64 + self.next_id,
        });
        let fields = message.as_object_mut().unwrap();
        fields.extend(entry.as_object().unwrap().clone());
        // The queue only carries what people wrote to the user directly.
        if !to.starts_with('9') {
            user.queue.push(message.clone());
        }
        // Ids of groups start with a 9 here.
        let (cmd, list) = if to.starts_with('9') {
            (521, "groupMsgs")
        } else {
            (501, "msgs")
        };
        user.tell(cmd, &json!({list: [message]}));
        id
    }

    /// Tells a group what happened to a poll. The service itself is the sender.
    fn push_poll(&mut self, owner: &str, group: &str, content: &Value) {
        self.deliver(
            owner,
            "0",
            group,
            json!({"msgType": "group.poll", "content": content}),
        );
    }

    fn deliver_reaction(&mut self, owner: &str, from: &str, to: &str, content: &str) {
        self.next_id += 1;
        let entry = json!({"msgId": self.next_id.to_string(), "uidFrom": from, "idTo": to,
            "ts": 1_766_700_000_000_u64 + self.next_id, "content": content});
        let user = self.users.get_mut(owner).unwrap();
        user.tell(612, &json!({"reacts": [entry]}));
    }

    /// Takes a piece of a file. The last one is answered with what is needed to send it.
    fn take_piece(
        &mut self,
        uid: &str,
        path: &str,
        params: &Value,
        form: &[u8],
        base: &Url,
    ) -> Value {
        let find = |what: &[u8]| {
            form.windows(what.len())
                .position(|part| part == what)
                .unwrap()
        };
        let boundary = &form[..find(b"\r\n")];
        let start = find(b"\r\n\r\n") + 4;
        let end = form.len() - boundary.len() - 6;
        let name = format!("{uid}-{}", params["clientId"]);
        let file = self.files.entry(name.clone()).or_default();
        if params["chunkId"] == 1 {
            file.clear();
        }
        file.extend_from_slice(&form[start..end]);
        if params["chunkId"] != params["totalChunk"] {
            return json!({});
        }
        assert_eq!(params["totalSize"], file.len());
        let url = base.join(&format!("files/{name}")).unwrap();
        if path.contains("photo_original") {
            return json!({"photoId": "31", "normalUrl": url, "hdUrl": url, "thumbUrl": url});
        }
        let (what, data) = if path.contains("voice") {
            ("voice_aac_success", json!({"5": url, "6": url}))
        } else {
            ("file_done", json!({"url": url}))
        };
        let notice = json!({"controls": [{"content": {"act_type": what, "fileId": name, "data": data.to_string()}}]});
        let user = self.users.get_mut(uid).unwrap();
        if user.hold_files {
            user.held.push(notice);
        } else {
            // Before the answer, as it can happen.
            user.tell(601, &notice);
        }
        json!({"fileId": name, "clientFileId": params["clientId"]})
    }

    /// Carries out what a user asks for. `None` if there is no such request.
    fn act(&mut self, uid: &str, path: &str, body: &Value) -> Option<Value> {
        let names = ["toid", "toId", "grid"];
        let to = names.iter().find_map(|name| body[name].as_str());
        let to = to.unwrap_or_default().to_owned();
        let entry = |kind: &str, content: Value| json!({"cliMsgId": body["clientId"], "msgType": kind, "content": content});
        let entry = match path {
            "/api/group/mention" => {
                let mut entry = entry("webchat", body["message"].clone());
                entry["mentions"] = serde_json::from_str(body["mentionInfo"].as_str()?).ok()?;
                entry
            }
            "/api/group/seenv2" | "/api/group/typing" => return Some(json!({})),
            "/api/message/sms" | "/api/group/sendmsg" => {
                let content = match &body["textProperties"] {
                    Value::Null => body["message"].clone(),
                    looks => json!({"action": "rtf", "title": body["message"], "params": looks}),
                };
                entry("webchat", content)
            }
            "/api/message/quote" => {
                let mut entry = entry("webchat", body["message"].clone());
                entry["quote"] = json!({"globalMsgId": body["qmsgId"], "cliMsgId": body["qmsgCliId"],
                    "ownerId": body["qmsgOwner"], "fromD": "", "msg": body["qmsg"], "cliMsgType": body["qmsgType"]});
                entry
            }
            "/api/message/link" | "/api/group/sendlink" => {
                let params =
                    json!({"mediaTitle": body["title"], "src": body["src"], "type": body["type"]});
                entry(
                    "chat.recommended",
                    json!({"action": "recommened.link", "title": body["msg"], "description": body["desc"],
                        "href": body["href"], "thumb": body["thumb"], "params": params.to_string()}),
                )
            }
            "/api/message/gif" | "/api/group/gif" => {
                let params = json!({"width": body["width"], "height": body["height"]});
                entry(
                    "chat.gif",
                    json!({"href": body["href"], "thumb": body["thumb"], "params": params.to_string()}),
                )
            }
            "/api/message/sticker" => entry(
                "chat.sticker",
                json!({"id": body["stickerId"], "catId": body["cateId"], "type": body["type"]}),
            ),
            "/api/message/photo_original/send" => {
                let mut params =
                    json!({"width": body["width"], "height": body["height"], "hd": body["hdUrl"]});
                if body["isGroupLayout"] == 1 {
                    params["group_layout_id"] = body["groupLayoutId"].clone();
                    params["id_in_group"] = body["idInGroup"].clone();
                    params["total_item_in_group"] = body["totalItemInGroup"].clone();
                }
                entry(
                    "chat.photo",
                    json!({"title": body["desc"], "href": body["normalUrl"], "thumb": body["thumbUrl"], "params": params.to_string()}),
                )
            }
            "/api/message/asyncfile/msg" => {
                let params = json!({"fileSize": body["fileSize"], "fileExt": body["fileExt"], "checksum": body["checksum"]});
                entry(
                    "share.file",
                    json!({"title": body["fileName"], "href": body["fileUrl"], "params": params.to_string()}),
                )
            }
            "/api/message/forward" if body["msgType"] == 3 => {
                let info: Value = serde_json::from_str(body["msgInfo"].as_str()?).ok()?;
                let params = json!({"m4a": info["m4aUrl"], "duration": info["duration"]});
                entry(
                    "chat.voice",
                    json!({"href": info["voiceUrl"], "params": params.to_string()}),
                )
            }
            "/api/message/forward" if body["msgType"] == 5 => {
                let info: Value = serde_json::from_str(body["msgInfo"].as_str()?).ok()?;
                let params = json!({"duration": info["duration"], "width": info["width"], "height": info["height"]});
                entry(
                    "chat.video.msg",
                    json!({"href": info["videoUrl"], "thumb": info["thumbUrl"], "description": info["title"], "params": params.to_string()}),
                )
            }
            "/api/message/forward" if body["msgType"] == 6 => {
                let info: Value = serde_json::from_str(body["msgInfo"].as_str()?).ok()?;
                let known = &self.users[uid].friends;
                let who = known.iter().find(|friend| info["contactUid"] == friend.0)?;
                entry(
                    "chat.recommended",
                    json!({"action": "recommened.user", "title": who.1, "href": info["qrCodeUrl"], "params": who.0}),
                )
            }
            "/api/message/undo" => {
                let target =
                    json!({"globalMsgId": body["msgId"], "cliMsgId": body["cliMsgIdUndo"]});
                self.deliver(uid, "0", &to, entry("chat.undo", target.clone()));
                if self.users.contains_key(&to) {
                    self.deliver(&to, uid, "0", entry("chat.undo", target));
                }
                return Some(json!({}));
            }
            "/api/message/multi_undo" | "/api/group/multi_undomsg" => {
                let mut notices = serde_json::Map::new();
                for one in body["msgs"].as_array()? {
                    let target =
                        json!({"globalMsgId": one["globalMsgId"], "cliMsgId": one["cliMsgIdUndo"]});
                    let entry = json!({"cliMsgId": one["cliMsgId"], "msgType": "chat.undo", "content": target});
                    let notice = self.deliver(uid, "0", &to, entry);
                    notices.insert(one["cliMsgId"].to_string(), json!(notice));
                }
                return Some(json!({"status": 0, "data": notices}));
            }
            "/api/message/reaction" => {
                let content = body["react_list"][0]["message"].as_str()?.to_owned();
                self.deliver_reaction(uid, "0", &to, &content);
                return Some(json!({}));
            }
            "/api/message/delete" | "/api/message/seenv2" | "/api/message/typing" => {
                return Some(json!({}));
            }
            _ => return None,
        };
        Some(json!({"msgId": self.deliver(uid, "0", &to, entry)}))
    }
}

/// Every user has a key of their own, so a mix-up cannot go unnoticed.
pub fn key_of(uid: &str) -> String {
    let mut key = [7_u8; 16];
    key.iter_mut().zip(uid.bytes()).for_each(|(k, u)| *k = u);
    BASE64.encode(key)
}

fn cookie_user(headers: &HeaderMap) -> Option<String> {
    let cookies = headers.get(header::COOKIE)?.to_str().ok()?;
    cookies
        .split("; ")
        .find_map(|c| c.strip_prefix("zpw_sek=user-"))
        .map(str::to_owned)
}

/// Opens a request from before the session, or refuses it like the real server, which signs
/// everything it receives except for `unsigned`.
fn open(tag: &str, mut params: Params, unsigned: &str) -> Result<(RequestCipher, Value), Response> {
    let cipher = RequestCipher::from_parts(&params["zcid"], &params["zcid_ext"]);
    let signature = params.remove("signkey").unwrap();
    params.remove(unsigned);
    if sign(tag, &params) != signature {
        return Err(sealed(&cipher, &json!({"error_code": 18022})));
    }
    let body = serde_json::from_slice(&cipher.open(&params["params"]).unwrap()).unwrap();
    Ok((cipher, body))
}

fn sealed(cipher: &RequestCipher, inner: &Value) -> Response {
    Json(json!({"error_code": 0, "data": cipher.seal(&inner.to_string())})).into_response()
}

async fn request_code(State(shared): State<Arc<Shared>>, Query(params): Query<Params>) -> Response {
    let (cipher, _) = match open("reqqr", params, "") {
        Ok(request) => request,
        Err(refusal) => return refusal,
    };
    sealed(
        &cipher,
        &json!({"error_code": 0, "data": {
            "base64_qr": CODE, "token_id": "X", "qr_timeout": 180,
            "chk_wait_scan": shared.at("scan"), "chk_wait_cfirm": shared.at("confirm"),
        }}),
    )
}

async fn scan(State(shared): State<Arc<Shared>>) -> Response {
    let mut state = shared.lock();
    if state.changing && state.scanning.take().is_some() {
        state.changing = false;
        return Json(json!({"error_code": -20, "data": {
            "ntk": "zaloqr:v2_another", "base64_qr": "",
            "chk_wait_scan": shared.at("scan"), "chk_wait_cfirm": shared.at("confirm"),
        }}))
        .into_response();
    }
    if state.declining {
        return Json(json!({"error_code": -13, "error_message": "User reject"})).into_response();
    }
    match &state.scanning {
        Some(uid) => {
            Json(json!({"error_code": 0, "data": {"display_name": state.users[uid].name, "avatar": state.users[uid].avatar}}))
                .into_response()
        }
        None => StatusCode::REQUEST_TIMEOUT.into_response(),
    }
}

async fn confirm(State(shared): State<Arc<Shared>>) -> Response {
    let mut state = shared.lock();
    let scanned = if state.hesitating {
        None
    } else {
        state.scanning.take()
    };
    drop(state);
    let Some(uid) = scanned else {
        return StatusCode::REQUEST_TIMEOUT.into_response();
    };
    (
        [(header::SET_COOKIE, session_cookie(&uid))],
        Json(json!({"error_code": 0, "data": {"uid": uid}})),
    )
        .into_response()
}

fn session_cookie(uid: &str) -> String {
    format!("zpw_sek=user-{uid}; Path=/; Secure")
}

async fn by_password(State(shared): State<Arc<Shared>>, Form(params): Form<Params>) -> Response {
    let (cipher, body) = match open("loginbypasswv2", params, "") {
        Ok(request) => request,
        Err(refusal) => return refusal,
    };
    let text = |name: &str| body[name].as_str().unwrap().to_owned();
    let matches = |user: &User| {
        user.password.as_ref().is_some_and(|(phone, password)| {
            *phone == text("phone_num")
                && seal_password(phone, &text("imei"), &text("salt"), password) == text("password")
        })
    };
    let state = shared.lock();
    if let Some(letters) = &state.letters {
        let answer = text("cptch_answer");
        if answer != *letters {
            let code = if answer.is_empty() { 18029 } else { 18023 };
            return sealed(&cipher, &json!({"error_code": code}));
        }
    }
    match state.users.iter().find(|(_, user)| matches(user)) {
        Some((uid, _)) => (
            [(header::SET_COOKIE, session_cookie(uid))],
            sealed(&cipher, &json!({"error_code": 0, "data": {}})),
        )
            .into_response(),
        None => sealed(&cipher, &json!({"error_code": 18017})),
    }
}

/// The code that whoever has forgotten the password gets in a message.
pub const RESET_CODE: &str = "246810";

async fn number_of_whoever_forgot(
    State(shared): State<Arc<Shared>>,
    Query(params): Query<Params>,
) -> Response {
    let (cipher, body) = match open("verifyphone", params, "") {
        Ok(request) => request,
        Err(refusal) => return refusal,
    };
    let state = shared.lock();
    let is_known = |user: &User| {
        let known = user.password.as_ref();
        known.is_some_and(|(phone, _)| body["phone_num"] == *phone)
    };
    let code = if state.users.values().any(is_known) {
        0
    } else {
        18013
    };
    sealed(&cipher, &json!({"error_code": code, "data": {}}))
}

async fn code_of_whoever_forgot(Query(params): Query<Params>) -> Response {
    let (cipher, body) = match open("validateactivecode", params, "") {
        Ok(request) => request,
        Err(refusal) => return refusal,
    };
    if body["otp_code"] != RESET_CODE {
        return sealed(&cipher, &json!({"error_code": 18019}));
    }
    let data = json!({"token": "may-reset", "enk": key_of("reset"), "requireSEQ": 0});
    sealed(&cipher, &json!({"error_code": 0, "data": data}))
}

async fn new_password(State(shared): State<Arc<Shared>>, Query(params): Query<Params>) -> Response {
    let (cipher, body) = match open("loginbyresetpwd", params, "") {
        Ok(request) => request,
        Err(refusal) => return refusal,
    };
    if body["resetpwd_token"] != "may-reset" || body["passwd"] != body["re_passwd"] {
        return sealed(&cipher, &json!({"error_code": 18052}));
    }
    let key = SessionKey::from_base64(&key_of("reset")).unwrap();
    let password = key.open(body["passwd"].as_str().unwrap()).unwrap();
    let password = String::from_utf8(password).unwrap();
    let mut state = shared.lock();
    let user = state.users.iter_mut().find_map(|(uid, user)| {
        let (phone, old) = user.password.as_mut()?;
        (body["phone_num"] == *phone).then_some((uid, old))
    });
    let (uid, old) = user.unwrap();
    *old = password;
    (
        [(header::SET_COOKIE, session_cookie(uid))],
        sealed(&cipher, &json!({"error_code": 0, "data": {}})),
    )
        .into_response()
}

/// Any picture will do: the tests know what is to be read.
async fn picture_of_letters(
    State(_): State<Arc<Shared>>,
    Query(params): Query<Params>,
) -> Response {
    let (cipher, _) = match open("getcaptcha", params, "") {
        Ok(request) => request,
        Err(refusal) => return refusal,
    };
    let data = json!({"captcha_img": CODE, "token": "T", "expiration_time": 300});
    sealed(&cipher, &json!({"error_code": 0, "data": data}))
}

async fn login_info(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Query(params): Query<Params>,
) -> Response {
    if shared.lock().is_away {
        return StatusCode::BAD_GATEWAY.into_response();
    }
    let (cipher, body) = match open("getlogininfo", params, "") {
        Ok(request) => request,
        Err(refusal) => return refusal,
    };
    let uid = cookie_user(&headers).unwrap();
    let hold = shared.lock().users[&uid].hold_info;
    tokio::time::sleep(hold).await;
    let mut state = shared.lock();
    if state.users[&uid].expired {
        return sealed(&cipher, &json!({"error_code": 600}));
    }
    state
        .devices
        .insert(body["imei"].as_str().unwrap().into(), uid.clone());
    let here = json!([shared.url.as_str()]);
    let services =
        im_transport::Service::ALL.map(|service| (service.name().to_owned(), here.clone()));
    let services = serde_json::Map::from_iter(services);
    let socket = shared.url.as_str().replace("http", "ws");
    sealed(
        &cipher,
        &json!({"error_code": 0, "data": {
            "uid": uid, "display_name": (!state.users[&uid].is_nameless).then(|| state.users[&uid].name.clone()), "send2me_id": "1000999", "zpw_enk": key_of(&uid), "zpw_ws": [socket],
            "zpw_service_map_v3": services,
        }}),
    )
}

async fn file(
    State(shared): State<Arc<Shared>>,
    Path(name): Path<String>,
    headers: HeaderMap,
) -> Response {
    assert!(cookie_user(&headers).is_none(), "files need no cookie");
    let mut state = shared.lock();
    *state.reads.entry(name.clone()).or_default() += 1;
    let Some(bytes) = state.files.get(&name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    // From some place on, as those who watch films want it.
    let range = headers.get("range").and_then(|range| range.to_str().ok());
    let from = range.and_then(|range| range.strip_prefix("bytes=")?.strip_suffix('-'));
    let from = from.and_then(|from| from.parse::<usize>().ok());
    match from.filter(|_| !name.starts_with("whole")) {
        Some(from) if from < bytes.len() => {
            let part = format!("bytes {from}-{}/{}", bytes.len() - 1, bytes.len());
            let bytes = bytes[from..].to_vec();
            (
                StatusCode::PARTIAL_CONTENT,
                [("content-range", part)],
                bytes,
            )
                .into_response()
        }
        _ => bytes.clone().into_response(),
    }
}

/// Listens to a recording. The words come over the socket, even before the answer.
fn listen(user: &mut User, path: &str, body: &Value) -> Option<Value> {
    if path != "/api/aifeatures/voice2text" {
        return None;
    }
    user.asked += 1;
    let request = format!("heard-{}", user.asked);
    let data = json!({"err": i32::from(user.words.is_none()), "has_more": 0, "req_id": request,
        "text": user.words, "url": body["url"]});
    let content =
        json!({"act_type": "voice2text", "act": "convert_finish", "data": data.to_string()});
    user.tell(601, &json!({"controls": [{"content": content}]}));
    Some(json!({"error_code": 0, "data": {"req_id": request}}))
}

/// Answers with the error code and the data.
fn remind(user: &mut User, path: &str, body: &Value) -> Option<Value> {
    let data = |text: &Value| serde_json::from_str::<Value>(text.as_str().unwrap()).unwrap();
    Some(match path {
        "/api/board/oneone/list" => {
            let uid = data(&body["objectData"])["uid"].clone();
            let of = user.reminders.iter().filter(|entry| entry["toUid"] == uid);
            let list: Vec<_> = of.cloned().collect();
            if list.is_empty() {
                json!({"error_code": -1, "data": "[]"})
            } else {
                json!({"error_code": 0, "data": list})
            }
        }
        _ if user.refuse.is_some() => return None,
        "/api/board/oneone/create" => {
            let mut reminder = data(&body["objectData"]);
            reminder["reminderId"] = json!((900_001 + user.reminders.len()).to_string());
            user.reminders.push(reminder.clone());
            json!({"error_code": 0, "data": reminder})
        }
        "/api/board/oneone/update" => {
            let new = data(&body["objectData"]);
            let id = &new["reminderId"];
            let old = user.reminders.iter_mut();
            *old.into_iter().find(|entry| entry["reminderId"] == *id)? = new.clone();
            json!({"error_code": 0, "data": new})
        }
        "/api/board/oneone/remove" => {
            let kept = |entry: &Value| entry["reminderId"] != body["reminderId"];
            user.reminders.retain(kept);
            json!({"error_code": 0, "data": 1})
        }
        _ => return None,
    })
}

/// A phone with Android packs what it has into one file.
fn hand_over(
    user: &mut User,
    path: &str,
    body: &Value,
    place: &str,
    files: &mut Vec<(String, Vec<u8>)>,
) -> Option<Value> {
    let data = match path {
        "/api/message/pull_mobile_msg" => {
            let answer = user.phone.as_ref().map(|phone| phone.pack(body));
            let answer = answer.unwrap_or_default();
            for (act, data) in answer.controls {
                let data = data.to_string().replace("$files", place);
                let content = json!({"act_type": "transfer_msg", "act": act, "data": data});
                user.tell(601, &json!({"controls": [{"content": content}]}));
            }
            files.extend(answer.files);
            json!({})
        }
        "/api/message/cancel_pull_mobile_msg" | "/api/message/delete_snapshot_mobile_msg" => {
            json!("")
        }
        "/api/znoise" => phone::unnumber(body),
        _ => return None,
    };
    Some(json!({"error_code": 0, "data": data}))
}

/// Pinned messages. A conversation has room for three.
fn keep_in_sight(user: &mut User, uid: &str, path: &str, body: &Value) -> Option<Value> {
    let direct = path.starts_with("/api/friendboard/");
    let topic = if direct { &body["topic"] } else { body };
    let (list, version) = if direct {
        ("data", "version")
    } else {
        ("items", "boardVersion")
    };
    let of = ["conversationId", "groupId", "grid"];
    let of = of.iter().find_map(|name| body[*name].as_str())?.to_owned();
    let known = user.in_sight.iter().filter(|(place, _)| *place == of);
    let state = user.in_sight.len();
    match path {
        "/api/friendboard/list" | "/api/board/pin/list" => {
            let known: Vec<_> = known.map(|(_, pin)| pin).collect();
            if known.is_empty() && !direct {
                return Some(json!({"error_code": 265}));
            }
            return Some(json!({"error_code": 0, "data": {list: known, version: state}}));
        }
        "/api/friendboard/create" | "/api/board/topic/createv2" if topic["type"] == 2 => {
            if user.refuse.is_some() || known.count() == 3 {
                return Some(json!({"error_code": 1}));
            }
            let id = (800_001 + state).to_string();
            let pin = json!({"id": id, "type": 2, "creatorId": uid, "params": topic["params"]});
            user.in_sight.insert(0, (of, pin));
        }
        "/api/board/pinv2" => {
            if user.refuse.is_some() || known.count() == 3 {
                return Some(json!({"error_code": 1}));
            }
            let item = &body["topicId"];
            let pin = json!({"id": item, "type": body["type"], "creatorId": uid,
                "params": json!({"title": format!("#{}", item.as_str()?)}).to_string()});
            user.in_sight.insert(0, (of, pin));
        }
        "/api/board/pin/update" => {
            if user.refuse.is_some() || body[version] != state {
                return Some(json!({"error_code": 183}));
            }
            let order = body["topics"].as_array()?;
            let place = |(_, pin): &(String, Value)| {
                order.iter().position(|topic| topic["topicId"] == pin["id"])
            };
            user.in_sight.sort_by_key(place);
        }
        "/api/board/unpinv2" => {
            if user.refuse.is_some() || body[version] != state {
                return Some(json!({"error_code": 183}));
            }
            user.in_sight
                .retain(|(_, pin)| pin["id"] != body["topic"]["topicId"]);
        }
        "/api/friendboard/multi_unpin" | "/api/board/multi_unpin" => {
            // The change has to be made to the list as it is.
            if user.refuse.is_some() || body[version] != state {
                return Some(json!({"error_code": 183}));
            }
            let gone = body["topics"].as_array()?;
            let gone = |pin: &Value| gone.iter().any(|topic| topic["topicId"] == pin["id"]);
            user.in_sight
                .retain(|(place, pin)| *place != of || !gone(pin));
        }
        _ => return None,
    }
    Some(json!({"error_code": 0, "data": {}}))
}

/// What was sent to a group: two at a time, the latest first.
fn look_up(user: &User, path: &str, body: &Value) -> Option<Value> {
    if path != "/api/mediastore/list" {
        return None;
    }
    let Some(code) = user.refuse else {
        let all = user.shelf.iter().rev();
        let all = all.filter(|entry| {
            entry["group_id"] == body["group_id"] && entry["type"] == body["media_type"]
        });
        let from = body["last_id"]
            .as_str()
            .map(|id| id.parse::<i64>().unwrap());
        let mut rest =
            all.filter(|entry| from.is_none_or(|from| entry["id"].as_i64().unwrap() < from));
        let items: Vec<_> = rest.by_ref().take(2).cloned().collect();
        let last = items.last().map_or(json!(0), |entry| entry["id"].clone());
        let more = u8::from(rest.next().is_some());
        return Some(
            json!({"error_code": 0, "data": {"items": items, "last_id": last, "has_more": more, "isLimitPermission": false}}),
        );
    };
    Some(json!({"error_code": code}))
}

/// What is behind a link, moving pictures, and texts in another language. The files are there if a test has put them.
fn look_behind(path: &str, body: &Value, files: &str) -> Option<Value> {
    if path == "/api/aifeatures/translate/v1/manual" {
        assert_ne!(body["srcLang"], body["desLang"]);
        if body["msg"]["text"].as_str()?.starts_with("Overload") {
            return Some(json!({"error_code": -69}));
        }
        let text = format!(
            "{}: {}",
            body["desLang"].as_str()?,
            body["msg"]["text"].as_str()?
        );
        return Some(
            json!({"error_code": 0, "data": {"metadata": {"immutableItems": []}, "reqId": body["reqId"], "text": text}}),
        );
    }
    if path == "/api/message/giphy/cates" {
        let topic = |name: &str, english: &str, words: &str| json!({"id": 1, "type": 1, "icon": "", "name": name, "enName": english, "keywords": [format!("  {words}  ")]});
        let list = [
            topic("Chào", "Hello", "hello"),
            topic("Hư không", "Void", "nothing"),
        ];
        return Some(json!({"error_code": 0, "data": {"data_list": list, "has_more": 0}}));
    }
    if path.starts_with("/api/message/giphy/") {
        let size =
            |name: String| json!({"url": format!("{files}{name}"), "width": 64, "height": 48});
        let from = body["offset"].as_u64()?;
        let any = body["keyword"] != "nothing";
        let list = (from..from + 3).filter(|_| any).map(|n| {
            json!({"id": n.to_string(), "normal": size(format!("gif{n}")), "preview": size(format!("still{n}"))})
        });
        let list: Vec<_> = list.collect();
        return Some(
            json!({"error_code": 0, "data": {"data_list": list, "has_more": u8::from(from == 0 && any)}}),
        );
    }
    if path != "/api/message/parselink" {
        return None;
    }
    let picture = format!("{files}preview");
    let link = body["link"].as_str()?;
    let found = if link.ends_with("nothing") {
        json!({"href": link})
    } else {
        json!({"title": "A page", "desc": "What it is\nabout", "src": "example.com", "href": link, "thumb": picture,
            "media": {"type": 0, "artist": "", "streamUrl": "", "stream_icon": ""}})
    };
    Some(json!({"error_code": 0, "data": {"data": found, "error_maps": {}}}))
}

/// Prepared texts. There is room for two.
fn prepare(user: &mut User, path: &str, body: &Value) -> Option<Value> {
    let item = |id: &Value| json!({"id": id, "keyword": body["keyword"], "type": 0, "media": null, "message": body["message"]});
    let (list, made) = &mut user.quick;
    match path {
        "/api/quickmessage/list" => {}
        "/api/quickmessage/create" if list.len() == 2 => return Some(json!({"error_code": 821})),
        "/api/quickmessage/create" => {
            *made += 1;
            list.push(item(&json!(made)));
        }
        "/api/quickmessage/update" => {
            let id = &body["itemId"];
            let known = list.iter_mut().find(|entry| entry["id"] == *id)?;
            *known = item(id);
        }
        "/api/quickmessage/delete" => {
            let gone = body["itemIds"].as_array().unwrap();
            list.retain(|entry| !gone.contains(&entry["id"]));
        }
        _ => return None,
    }
    Some(json!({"error_code": 0, "data": {"items": list, "cursor": 1, "version": 1}}))
}

/// Pins, silence and labels.
fn arrange(user: &mut User, path: &str, body: &Value) -> Option<Value> {
    let changes = ["/update", "/setmute", "/profile/status", "/add-remove"]
        .iter()
        .any(|part| path.contains(part));
    if changes && user.refuse.is_some() {
        return None;
    }
    Some(match path {
        "/api/pinconvers/list" => json!({"conversations": user.pinned, "version": 1}),
        "/api/pinconvers/updatev2" => {
            let name = body["conversations"][0].as_str().unwrap().to_owned();
            user.pinned.retain(|pinned| *pinned != name);
            if body["actionType"] == 1 {
                user.pinned.insert(0, name);
            }
            json!("")
        }
        "/api/social/profile/getmute" => {
            let of = |kind| {
                let entries = user.muted.iter().filter(move |(other, _)| *other == kind);
                entries.map(|(_, entry)| entry.clone()).collect::<Vec<_>>()
            };
            json!({"chatEntries": of(1), "groupChatEntries": of(2)})
        }
        "/api/social/profile/setmute" => {
            user.muted.retain(|(_, entry)| entry["id"] != body["toid"]);
            if body["action"] == 1 {
                let entry = json!({"id": body["toid"], "duration": body["duration"], "startTime": body["startTime"]});
                user.muted.push((body["muteType"].as_i64().unwrap(), entry));
            }
            json!("")
        }
        "/api/convlabel/get" => {
            let labels = if user.labels.is_empty() {
                "[]"
            } else {
                &user.labels
            };
            json!({"labelData": labels, "version": 1, "lastUpdateTime": 1})
        }
        "/api/setting/me" => {
            let mut settings = json!({"accept_stranger_call": 2, "add_friend_via_contact": 1,
                "add_friend_via_group": 1, "add_friend_via_phone": 1, "add_friend_via_qr": 1,
                "display_on_recommend_friend": 1, "display_seen_status": 1, "receive_message": 1,
                "setting_2FA_status": 0, "show_online_status": false, "view_birthday": 0,
                "archived_chat_status": i32::from(user.two_boxes)});
            for (name, value) in &user.settings {
                settings[name] = value.clone();
            }
            settings
        }
        "/api/setting/update" if body.get("archivedChatStatus").is_some() => {
            user.two_boxes = body["archivedChatStatus"] == 1;
            json!("")
        }
        "/api/archivedchat/list" => json!({"items": user.aside, "version": 1}),
        "/api/archivedchat/update" => {
            for entry in body["ids"].as_array().unwrap() {
                user.aside.retain(|known| known != entry);
                if body["actionType"] == 0 {
                    user.aside.push(entry.clone());
                }
            }
            json!({"needResync": false, "version": 2})
        }
        "/api/setting/update" => {
            user.settings.extend(body.as_object().unwrap().clone());
            json!("")
        }
        "/api/social/profile/me-v2" => {
            let (birthday, gender, words, picture) = &user.own;
            let birthday = if birthday.is_empty() {
                "01/02/1990"
            } else {
                birthday
            };
            json!({"profile": {"userId": "1000001", "displayName": user.name, "zaloName": user.name, "sdob": birthday,
                "gender": gender, "status": words, "avatar": picture, "phoneNumber": "84900000001",
                "bizPkg": {"label": null, "pkgId": 0}}})
        }
        "/api/social/profile/update" => {
            let profile: Value = serde_json::from_str(body["profile"].as_str().unwrap()).unwrap();
            let date: Vec<_> = profile["dob"].as_str().unwrap().split('-').collect();
            user.name = profile["name"].as_str().unwrap().into();
            user.own.0 = format!("{}/{}/{}", date[2], date[1], date[0]);
            user.own.1 = profile["gender"].as_i64().unwrap();
            json!("")
        }
        // As the real one, it says yes and nothing in a profile changes.
        "/api/social/oa/block" | "/api/social/oa/unblock" => json!(""),
        "/api/social/avatar-list" => {
            let photo = |(id, url): &(String, String)| json!({"photoId": id, "bkUrl": url});
            let photos: Vec<_> = user.own_pictures.iter().map(photo).collect();
            json!({"albumId": "0", "hasMore": 0, "photos": photos})
        }
        "/api/social/reuse-avatar" => {
            let known = &mut user.own_pictures;
            let place = known.iter().position(|(id, _)| body["photoId"] == *id)?;
            let again = known.remove(place);
            user.own.3.clone_from(&again.1);
            known.insert(0, again);
            Value::Null
        }
        "/api/social/del-avatars" => {
            let which: Value = serde_json::from_str(body["delPhotos"].as_str()?).ok()?;
            let id = which[0]["photoId"].clone();
            user.own_pictures.retain(|(known, _)| id != *known);
            json!({"delPhotoIds": [id], "errMap": {}})
        }
        "/api/social/profile/status" => {
            if !user.drops_words {
                user.own.2 = body["status"].as_str().unwrap().into();
            }
            json!("")
        }
        "/api/conv/addUnreadMark" => {
            let marks: Value = serde_json::from_str(body["param"].as_str().unwrap()).unwrap();
            for list in ["convsUser", "convsGroup"] {
                for entry in marks[list].as_array().unwrap() {
                    let id = entry["id"].as_str().unwrap().to_owned();
                    user.marked
                        .push((list.into(), id, entry["ts"].as_i64().unwrap()));
                }
            }
            json!({"data": "{\"updateId\":1}", "status": 0})
        }
        "/api/conv/removeUnreadMark" => {
            let marks: Value = serde_json::from_str(body["param"].as_str().unwrap()).unwrap();
            for list in ["convsUser", "convsGroup"] {
                for entry in marks[format!("{list}Data")].as_array().unwrap() {
                    let later = entry["ts"].as_i64().unwrap();
                    user.marked
                        .retain(|(of, id, ts)| of != list || entry["id"] != **id || *ts >= later);
                }
            }
            json!({"data": "{\"updateId\":1}", "status": 0})
        }
        "/api/conv/getUnreadMark" => {
            let of = |list: &str| {
                let marks = user.marked.iter().filter(|(of, ..)| of == list);
                Value::from_iter(marks.map(|(_, id, ts)| json!({"id": id.parse::<u64>().unwrap(), "ts": ts, "cliMsgId": -1})))
            };
            let lists = json!({"convsUser": of("convsUser"), "convsGroup": of("convsGroup")});
            json!({"data": lists.to_string(), "status": 0})
        }
        "/api/hiddenconvers/get-all" => {
            json!({"pin": user.hidden_pin, "threads": user.hidden})
        }
        "/api/hiddenconvers/update-pin" => {
            user.hidden_pin = body["new_pin"].clone();
            json!("")
        }
        "/api/hiddenconvers/add-remove" => {
            let list = |name: &str| -> Vec<Value> {
                serde_json::from_str(body[name].as_str().unwrap()).unwrap()
            };
            user.hidden.extend(list("add_threads"));
            let gone = list("del_threads");
            user.hidden.retain(|entry| !gone.contains(entry));
            json!("")
        }
        "/api/conv/autodelete/getConvers" => json!({"convers": user.lifetimes}),
        "/api/conv/autodelete/updateConvers" => {
            user.lifetimes
                .retain(|entry| entry["destId"] != body["threadId"]);
            if body["ttl"] != 0 {
                user.lifetimes.push(json!({"destId": body["threadId"],
                    "isGroup": body["isGroup"] == 1, "ttl": body["ttl"], "createdAt": 1}));
            }
            json!("")
        }
        "/api/convlabel/update" => {
            user.labels = body["labelData"].as_str().unwrap().into();
            json!({})
        }
        _ => return None,
    })
}

fn new_group(
    id: &str,
    name: &str,
    owner: &str,
    first: (String, String),
    others: &[(&str, &str)],
) -> Group {
    let others = others
        .iter()
        .map(|(id, name)| ((*id).into(), (*name).into()));
    Group {
        id: id.into(),
        name: name.into(),
        members: std::iter::once(first).chain(others).collect(),
        owner: owner.into(),
        deputies: vec![],
        settings: json!({"signAdminMsg": 1, "enableMsgHistory": 1}),
        link: String::new(),
        waiting: vec![],
        blocked: vec![],
        avatar: String::new(),
        board: vec![],
    }
}

fn tell_of_group(user: &mut User, group: &str, act: &str) {
    let data = json!({"groupId": group}).to_string();
    let control = json!({"content": {"act_type": "group", "act": act, "data": data}});
    user.tell(601, &json!({"controls": [control]}));
}

impl Inner {
    /// Polls and notes. See `contract/http/group` and `contract/http/group_board`.
    fn put_up(&mut self, uid: &str, path: &str, body: &Value) -> Option<Value> {
        let sent = |data: Value| Some(json!({"error_code": 0, "data": data}));
        if !path.starts_with("/api/poll/") && !path.starts_with("/api/board/") {
            return None;
        }
        self.next_id += 1;
        let number = 700_000 + self.next_id;
        let user = self.users.get_mut(uid)?;
        if user.refuse.is_some() && !path.ends_with("/list") {
            return None;
        }
        let name = user.name.clone();
        if let Some(act) = path.strip_prefix("/api/poll/") {
            if act == "create" {
                let texts = body["options"].as_array()?.iter().enumerate();
                let options = texts.map(|(place, text)| {
                    json!({"option_id": number * 10 + place as u64, "content": text, "votes": 0, "voted": false, "voters": []})
                });
                let mut poll = body.clone();
                poll["poll_id"] = json!(number);
                poll["options"] = options.collect();
                poll["creator"] = json!(uid);
                poll["closed"] = json!(false);
                poll["num_vote"] = json!(0);
                poll["created_time"] = json!(1);
                let group = body["group_id"].as_str()?.to_owned();
                let home = user.groups.iter_mut().find(|one| one.id == group)?;
                home.board.insert(0, json!({"boardType": 3, "data": poll}));
                let params = json!({"pollId": number, "uid": uid, "question": body["question"], "groupId": group, "msg": {"vi": "x"}});
                let content = json!({"action": "create", "params": params.to_string()});
                self.push_poll(uid, &group, &content);
                return sent(poll);
            }
            let boards = user
                .groups
                .iter_mut()
                .map(|group| (group.id.clone(), &mut group.board));
            let mut items =
                boards.flat_map(|(id, board)| board.iter_mut().map(move |item| (id.clone(), item)));
            let (group, item) =
                items.find(|(_, item)| item["data"]["poll_id"] == body["poll_id"])?;
            let poll = &mut item["data"];
            if act == "detail" {
                return sent(poll.clone());
            }
            if poll["closed"] == true {
                return Some(json!({"error_code": 1}));
            }
            match act {
                "vote" => {
                    let chosen = body["option_ids"].as_array()?;
                    for option in poll["options"].as_array_mut()? {
                        let ours = chosen.contains(&option["option_id"]);
                        option["voted"] = json!(ours);
                        option["votes"] = json!(u8::from(ours));
                        option["voters"] = if ours { json!([uid]) } else { json!([]) };
                    }
                    poll["num_vote"] = json!(u8::from(!chosen.is_empty()));
                }
                "option/add" => {
                    let new: Value = serde_json::from_str(body["new_options"].as_str()?).ok()?;
                    let option = json!({"option_id": number * 10, "content": new[0]["content"], "votes": 0, "voted": false, "voters": []});
                    poll["options"].as_array_mut()?.push(option);
                }
                "end" => poll["closed"] = json!(true),
                "share" => {}
                _ => return None,
            }
            let words = format!("{name} đã thay đổi bình chọn");
            let params = json!({"pollId": body["poll_id"], "uid": uid, "question": poll["question"], "msg": {"vi": words}});
            let content = json!({"action": act, "params": params.to_string()});
            let answer = json!({"options": poll["options"]});
            self.push_poll(uid, &group, &content);
            return sent(answer);
        }
        // Asked for without its group.
        if path == "/api/board/topic/listResponseEvent" {
            let mut items = user.groups.iter().flat_map(|group| &group.board);
            let one = items.find(|item| item["data"]["id"] == body["eventId"])?;
            let said = &one["data"]["responseMem"]["myResp"];
            let us = |kind: i64| if *said == kind { vec![uid] } else { Vec::new() };
            return sent(json!({"acceptMember": us(1), "rejectMember": us(2)}));
        }
        let asked: Value = body["objectData"]
            .as_str()
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_default();
        let group = body["group_id"]
            .as_str()
            .or_else(|| body["grid"].as_str())
            .or_else(|| asked["group_id"].as_str())?;
        let board = &mut user.groups.iter_mut().find(|one| one.id == group)?.board;
        let note = json!({"id": body["topicId"].as_str().map_or(number.to_string(), Into::into), "params": body["params"],
            "creatorId": uid, "createTime": 1, "startTime": body["startTime"], "repeat": body["repeat"]});
        let answer = match path {
            "/api/board/list" => json!({"count": board.len(), "items": board}),
            "/api/board/listReminder" => board
                .iter()
                .filter(|item| item["data"]["startTime"].as_i64() > Some(0))
                .cloned()
                .collect(),
            "/api/board/topic/updateEventResponse" => {
                let one = board
                    .iter_mut()
                    .find(|item| item["data"]["id"] == body["eventId"])?;
                let count = |kind: i64| i32::from(body["type"] == kind);
                one["data"]["responseMem"] = json!({"acceptMember": count(1), "rejectMember": count(2), "myResp": body["type"]});
                json!("")
            }
            "/api/board/topic/createv2" => {
                board.insert(0, json!({"boardType": 1, "data": note}));
                note
            }
            "/api/board/topic/updatev2" => {
                let old = board
                    .iter_mut()
                    .find(|item| item["data"]["id"] == body["topicId"])?;
                old["data"] = note.clone();
                note
            }
            "/api/board/topic/remove" => {
                board.retain(|item| item["data"]["id"] != body["topicId"]);
                json!("")
            }
            _ => return None,
        };
        sent(answer)
    }
}

/// Members, settings and links of groups. See `contract/http/group`.
fn gather(user: &mut User, uid: &str, path: &str, body: &Value) -> Option<Value> {
    let path = path.strip_prefix("/api/group/")?;
    let text = |name: &str| body[name].as_str().unwrap_or_default().to_owned();
    let people: Vec<String> = body["members"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|id| id.as_str().map(Into::into))
        .collect();
    let friends = user.friends.clone();
    let friend = |id: &String| friends.iter().find(|(friend, _)| friend == id).cloned();
    // Only friends can be added.
    let left_out: Vec<_> = people.iter().filter(|id| friend(id).is_none()).collect();
    let added: Vec<_> = people.iter().filter_map(friend).collect();
    let left_out = json!({"errorMembers": left_out, "error_data": {}});
    let sent = |data: Value| Some(json!({"error_code": 0, "data": data}));
    let link = text("link");
    match path {
        "inv-box/list" => {
            let list = user.invited.iter().map(|(group, by, _, waits)| {
                json!({"groupInfo": {"groupId": group.id, "name": group.name, "avt": ""}, "type": u8::from(*waits),
                    "inviterInfo": {"id": "7", "dName": by, "zaloName": by, "avatar": ""}, "expiredTs": 0})
            });
            let list: Vec<_> = list.collect();
            return sent(json!({"hasMore": false, "total": list.len(), "invitations": list}));
        }
        "inv-box/join" => {
            let id = text("grid");
            let place = user.invited.iter().position(|(group, ..)| group.id == id)?;
            if user.invited[place].2 {
                user.invited[place].3 = true;
                return Some(json!({"error_code": 240}));
            }
            let (mut group, ..) = user.invited.remove(place);
            group.members.push((uid.into(), user.name.clone()));
            user.groups.push(group);
            return sent(json!(""));
        }
        "inv-box/mdel-inv" => {
            let gone: Value = serde_json::from_str(&text("invitations")).ok()?;
            user.invited
                .retain(|(group, ..)| gone[0]["grid"] != *group.id);
            return sent(json!(""));
        }
        "create/v2" => {
            let id = format!("9{}", body["clientId"]);
            let ourselves = (uid.to_owned(), user.name.clone());
            let mut group = new_group(&id, &text("gname"), uid, ourselves, &[]);
            group.members.extend(added);
            user.groups.push(group);
            let mut answer = left_out;
            answer["groupId"] = json!(id);
            return sent(answer);
        }
        "link/ginfo" | "link/join" => {
            let place = user
                .offered
                .iter()
                .position(|(group, _)| group.link == link);
            let Some(place) = place else {
                return Some(json!({"error_code": 227}));
            };
            let (group, approval) = &user.offered[place];
            if path == "link/ginfo" {
                let members = group.members.iter();
                let members =
                    members.map(|(id, name)| json!({"id": id, "dName": name, "avatar": ""}));
                let mut about = about_group(group);
                about["groupId"] = json!(group.id);
                about["currentMems"] = members.collect();
                return sent(about);
            }
            if *approval {
                return Some(json!({"error_code": 240}));
            }
            let (mut group, _) = user.offered.remove(place);
            group.members.push((uid.into(), user.name.clone()));
            user.groups.push(group);
            return sent(json!(""));
        }
        _ => {}
    }
    let id = body["grids"][0]
        .as_str()
        .or_else(|| body["grid"].as_str())?;
    let place = user.groups.iter().position(|group| group.id == id)?;
    let group = &mut user.groups[place];
    let manages = group.owner == uid || group.deputies.iter().any(|one| one == uid);
    let refused = Some(json!({"error_code": 166}));
    let mut answer = json!("");
    let act = match path {
        "invite/v2" => {
            group.members.extend(added);
            answer = left_out;
            "join"
        }
        "link/detail" if group.link.is_empty() => return sent(json!({"enabled": 0})),
        "link/detail" => return sent(json!({"enabled": 1, "link": group.link})),
        "leave" => {
            user.groups.remove(place);
            "leave"
        }
        "updateinfo" if manages || group.settings["blockName"] != 1 => {
            group.name = text("gname");
            "update"
        }
        // What follows is for those who manage the group.
        "kickout"
        | "admins/add"
        | "admins/remove"
        | "change-owner"
        | "disperse"
        | "link/new"
        | "link/disable"
        | "setting/update"
        | "updateinfo"
        | "pending-mems/list"
        | "pending-mems/review"
        | "blockedmems/list"
        | "blockedmems/add"
        | "blockedmems/remove"
            if !manages =>
        {
            return refused;
        }
        "pending-mems/list" => {
            let users = group.waiting.iter();
            let users = users.map(|(id, name)| json!({"uid": id, "dpn": name, "avatar": ""}));
            return sent(json!({"time": 1, "users": Value::from_iter(users)}));
        }
        "blockedmems/list" => {
            let users = group.blocked.iter();
            let users = users.map(|(id, name)| json!({"id": id, "dName": name, "avatar": ""}));
            return sent(json!({"blocked_members": Value::from_iter(users), "has_more": 0}));
        }
        "blockedmems/add" => {
            let these = group.members.iter().filter(|(id, _)| people.contains(id));
            group.blocked.extend(these.cloned());
            group.members.retain(|(id, _)| !people.contains(id));
            "block_member"
        }
        "blockedmems/remove" => {
            group.blocked.retain(|(id, _)| !people.contains(id));
            "unblock_member"
        }
        "pending-mems/review" => {
            let (these, others) = std::mem::take(&mut group.waiting)
                .into_iter()
                .partition::<Vec<_>, _>(|(id, _)| people.contains(id));
            group.waiting = others;
            if body["isApprove"] == 1 {
                group.members.extend(these);
            }
            answer = json!({&people[0]: 0});
            "join"
        }
        "kickout" => {
            group.members.retain(|(id, _)| !people.contains(id));
            answer = json!({"errorMembers": []});
            "remove_member"
        }
        "admins/add" => {
            group.deputies.extend(people);
            "add_admin"
        }
        "admins/remove" => {
            group.deputies.retain(|id| !people.contains(id));
            "remove_admin"
        }
        "change-owner" => {
            group.owner = text("newAdminId");
            "add_admin"
        }
        "disperse" => {
            user.groups.remove(place);
            "leave"
        }
        "link/new" => {
            group.link = format!("https://zalo.me/g/test{id}");
            answer = json!({"enabled": 1, "link": group.link});
            "new_link"
        }
        "link/disable" => {
            group.link.clear();
            "new_link"
        }
        "setting/update" => {
            group.settings = body.clone();
            "update_setting"
        }
        _ => return None,
    };
    tell_of_group(user, id, act);
    sent(answer)
}

fn about_group(group: &Group) -> Value {
    let versions = group.members.iter().map(|(uid, _)| format!("{uid}_1"));
    json!({
        "name": group.name, "avt": group.avatar, "desc": "", "creatorId": group.owner, "adminIds": group.deputies,
        "memVerList": Vec::from_iter(versions), "totalMember": group.members.len(), "setting": group.settings,
    })
}

/// Friends and requests. See `contract/http/friend`.
fn acquaint(user: &mut User, path: &str, body: &Value) -> Option<Value> {
    let id = body["fid"].as_str().or_else(|| body["toid"].as_str());
    let id = id.unwrap_or_default().to_owned();
    let about = |user: &User, id: &str| {
        let friend = user.friends.iter().find(|(friend, _)| friend == id);
        let stranger = user.strangers.iter().find(|(stranger, ..)| stranger == id);
        let name = friend
            .map(|(_, name)| name)
            .or(stranger.map(|(_, name, _)| name));
        json!({"userId": id, "displayName": name, "zaloName": name, "avatar": user.avatar, "cover": user.avatar, "status": "Xin chào", "sdob": "01/02/1990", "gender": 1, "phoneNumber": "84900000002",
            "type": i32::from(name.is_some_and(|name| name.ends_with(" OA"))), "isFr": i32::from(friend.is_some()), "isBlocked": i32::from(user.blocked.iter().any(|one| one == id))})
    };
    let done = json!({"error_code": 0, "data": ""});
    Some(match path {
        "/api/friend/profile/get" => {
            let phone =
                |phone: &str| body["phone"] == format!("84{}", phone.trim_start_matches('0'));
            match user.strangers.iter().find(|(_, _, number)| phone(number)) {
                Some((id, ..)) => json!({"error_code": 0, "data": about(user, id)}),
                None => json!({"error_code": 216}),
            }
        }
        "/api/social/friend/getprofiles/v2" => {
            let asked = body["friend_pversion_map"].as_array().unwrap().iter();
            let asked = asked.filter_map(|entry| entry.as_str()?.split('_').next());
            let found = asked.map(|id| (id.to_owned(), about(user, id)));
            json!({"error_code": 0, "data": {"changed_profiles": Value::Object(found.collect())}})
        }
        "/api/social/profile/avatar" => {
            json!({"error_code": 0, "data": {"full_avatar": user.large_avatar.as_ref().unwrap_or(&user.avatar)}})
        }
        "/api/friend/recommendsv2/list" => {
            let items = user.received.iter().map(|(id, words)| {
                let mut person = about(user, id);
                person["recommType"] = json!(2);
                person["recommInfo"] = json!({"message": words});
                json!({"recommItemType": 1, "dataInfo": person})
            });
            let suggested = user.suggested.iter().map(|id| {
                let mut person = about(user, id);
                person["recommType"] = json!(1);
                person["recommSrc"] = json!(5);
                json!({"recommItemType": 1, "dataInfo": person})
            });
            json!({"error_code": 0, "data": {"recommItems": Value::from_iter(items.chain(suggested))}})
        }
        "/api/friend/requested/list" => {
            let entries = user.asked_friends.iter().map(|(id, words)| {
                let mut person = about(user, id);
                person["fReqInfo"] = json!({"message": words, "time": -1});
                (id.clone(), person)
            });
            json!({"error_code": 0, "data": Value::Object(entries.collect())})
        }
        "/api/gid/decrypt" => {
            let ids: Vec<String> =
                serde_json::from_str(body["globalUids"].as_str().unwrap()).unwrap();
            let real = |id: &String| (id.clone(), json!(id.strip_prefix("noise-")));
            json!({"error_code": 0, "data": {"data": Value::Object(ids.iter().map(real).collect())}})
        }
        "/api/gid/encrypt" => {
            let ids: Vec<String> =
                serde_json::from_str(body["noiseUids"].as_str().unwrap()).unwrap();
            let noise = |id: &String| {
                let of = id.trim_start_matches('g');
                (id.clone(), json!(format!("noise-{of}")))
            };
            json!({"error_code": 0, "data": {"data": Value::Object(ids.iter().map(noise).collect())}})
        }
        "/api/friend/group/related" => {
            let ids: Vec<String> =
                serde_json::from_str(body["friend_ids"].as_str().unwrap()).unwrap();
            let has = |group: &&Group| group.members.iter().any(|(id, _)| *id == ids[0]);
            let groups = user.groups.iter().filter(has).map(|group| &group.id);
            json!({"error_code": 0, "data": {"groupRelateds": {&ids[0]: Vec::from_iter(groups)}}})
        }
        "/api/friend/sendreq" => {
            let words = body["msg"].as_str().unwrap().to_owned();
            user.asked_friends.push((id, words));
            done
        }
        "/api/friend/undo" => {
            user.asked_friends.retain(|(asked, _)| *asked != id);
            done
        }
        "/api/friend/recommendsv2/remove" => {
            assert_eq!((&body["src"], &body["type"]), (&json!(5), &json!(1)));
            user.suggested.retain(|id| body["uid"] != **id);
            done
        }
        "/api/friend/accept" | "/api/friend/reject" => {
            user.received.retain(|(from, _)| *from != id);
            if path.ends_with("accept") {
                let name = user.strangers.iter().find(|(stranger, ..)| *stranger == id);
                let name = name.map(|(_, name, _)| name.clone()).unwrap();
                user.friends.push((id, name));
            }
            done
        }
        "/api/friend/remove" => {
            user.friends.retain(|(friend, _)| *friend != id);
            done
        }
        "/api/friend/block" => {
            user.blocked.push(id);
            done
        }
        "/api/friend/unblock" => {
            user.blocked.retain(|one| *one != id);
            done
        }
        "/api/alias/list" => {
            let items = user.aliases.iter();
            let items = items.map(|(id, name)| json!({"userId": id, "alias": name}));
            json!({"error_code": 0, "data": {"items": Value::from_iter(items)}})
        }
        "/api/alias/update" | "/api/alias/remove" => {
            let id = body["friendId"].as_str().unwrap().to_owned();
            user.aliases.retain(|(one, _)| *one != id);
            if let Some(name) = body["alias"].as_str() {
                user.aliases.push((id, name.into()));
            }
            done
        }
        _ => return None,
    })
}

async fn service(
    State(shared): State<Arc<Shared>>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
    Query(query): Query<Params>,
    raw: Bytes,
) -> Response {
    if shared.lock().is_away {
        return StatusCode::BAD_GATEWAY.into_response();
    }
    let Some(uid) = cookie_user(&headers) else {
        return Json(json!({"error_code": 600})).into_response();
    };
    let key = SessionKey::from_base64(&key_of(&uid)).unwrap();
    if uri.path() == "/api/backuppc2mb/upload" {
        let (params, piece) = restore::parts(&raw);
        let params = serde_json::from_slice(&key.open(&params).unwrap()).unwrap();
        let mut state = shared.lock();
        let user = state.users.get_mut(&uid).unwrap();
        user.restore.take(&params, &piece);
        return Json(json!({"error_code": 0})).into_response();
    }
    let form: Params = url::form_urlencoded::parse(&raw).into_owned().collect();
    let body = query
        .get("params")
        .or_else(|| form.get("params"))
        .map_or(Value::Null, |params| {
            let plain = key
                .open(params)
                .expect("sealed with the key of another user");
            serde_json::from_slice(&plain).unwrap_or(Value::Null)
        });
    let path = uri.path().to_owned();
    let (delay, lose, answer) = {
        let mut state = shared.lock();
        let device = body["imei"]
            .as_str()
            .and_then(|device| state.devices.get(device).cloned());
        state.requests.push(Request {
            path: path.clone(),
            cookie_user: uid.clone(),
            payload_user: device,
            body: body.clone(),
        });
        let mut packed = Vec::new();
        let arranged = arrange(state.users.get_mut(&uid).unwrap(), &path, &body);
        let user = state.users.get_mut(&uid).unwrap();
        let reminded = listen(user, &path, &body)
            .or_else(|| keep_in_sight(user, &uid, &path, &body))
            .or_else(|| hand_over(user, &path, &body, &shared.at("files"), &mut packed))
            .or_else(|| remind(user, &path, &body))
            .or_else(|| prepare(user, &path, &body))
            .or_else(|| look_behind(&path, &body, shared.at("files/").as_ref()))
            .or_else(|| look_up(user, &path, &body))
            .or_else(|| calls::answer(user, &path, &body))
            .or_else(|| acquaint(user, &path, &body))
            .or_else(|| gather(user, &uid, &path, &body))
            .or_else(|| state.put_up(&uid, &path, &body))
            .or_else(|| {
                let data = match path.strip_prefix("/api/e2ee/pc/message/")? {
                    "undo" => state.act(&uid, "/api/message/undo", &body)?,
                    kind => state.pass_on(&uid, kind, &body),
                };
                Some(json!({"error_code": 0, "data": data}))
            });
        state.files.extend(packed);
        let user = &state.users[&uid];
        let (delay, mut lose) = (user.delay, false);
        let answer = if user.expired {
            json!({"error_code": 600})
        } else if let Some(answer) = reminded {
            answer
        } else if let Some(data) = arranged {
            json!({"error_code": 0, "data": data})
        } else {
            let data = match path.as_str() {
                "/api/social/friend/getfriends" => {
                    let friends = user.friends.iter();
                    json!(
                        friends
                            .map(|(uid, name)| json!({"userId": uid, "displayName": name, "avatar": user.avatar,
                                "lastActionTime": user.seen.get(uid).copied().unwrap_or(0),
                                "isBlocked": i32::from(user.blocked.contains(uid))}))
                            .collect::<Vec<_>>()
                    )
                }
                "/api/message/sticker/category/list/v2" => {
                    json!({"dataUrl": shared.at("files/catalog")})
                }
                "/api/message/sticker/personalized/list" => json!({"sticker_cates": [12]}),
                "/api/message/sticker/category/sticker_detail" => {
                    let pack: u32 = body["cid"].as_str().unwrap().parse().unwrap();
                    json!(
                        (1..=9)
                            .map(|n| json!({"id": pack * 100 + n, "cateId": pack, "type": 7}))
                            .collect::<Vec<_>>()
                    )
                }
                "/api/friend/mget-qr" => {
                    let who = body["fids"][0].as_str().unwrap();
                    json!({who: format!("https://qr.zdn.vn/{who}.jpg")})
                }
                "/api/message/sticker/suggest/keywords" => {
                    json!({"keywords": ["xin chào", "vui"], "word_search": 4})
                }
                "/api/message/sticker/suggest/stickers" => {
                    json!({"sugg_sticker": [{"sticker_id": 1207, "cate_id": 12, "type": 7}]})
                }
                "/api/message/sticker/search" => {
                    json!([{"sticker_id": 1105, "cate_id": 11, "type": 7}])
                }
                "/api/group/getlg/v4" => {
                    let ids: serde_json::Map<_, _> = user
                        .groups
                        .iter()
                        .map(|group| (group.id.clone(), json!("1")))
                        .collect();
                    json!({"gridVerMap": ids})
                }
                "/api/group/getmg-v2" => {
                    let info: serde_json::Map<_, _> = user
                        .groups
                        .iter()
                        .map(|group| (group.id.clone(), about_group(group)))
                        .collect();
                    json!({"gridInfoMap": info, "removedsGroup": []})
                }
                "/api/social/group/members" => {
                    let members = user.groups.iter().flat_map(|group| &group.members);
                    let profiles: serde_json::Map<_, _> = members
                        .map(|(uid, name)| (uid.clone(), json!({"displayName": name})))
                        .collect();
                    json!({"profiles": profiles})
                }
                "/api/preloadconvers/get-last-msgs" => {
                    let last: Vec<Value> = if user.preload {
                        user.queue.last().cloned().into_iter().collect()
                    } else {
                        vec![]
                    };
                    json!({"msgs": last, "groupMsgs": []})
                }
                path => {
                    let (refuse, swallow) = (user.refuse, user.swallow);
                    lose = swallow || user.drop_replies;
                    if let Some(code) = refuse {
                        return sealed_with(&key, &json!({"error_code": code}));
                    }
                    if swallow {
                        json!({})
                    } else if path == "/api/group/upavatar" || path == "/api/profile/upavatar" {
                        let head = String::from_utf8_lossy(&raw[..200.min(raw.len())]).into_owned();
                        assert!(head.contains("name=\"fileContent\""), "{head}");
                        // The picture is between the first empty line and the last boundary.
                        let start =
                            raw.windows(4).position(|four| four == b"\r\n\r\n").unwrap() + 4;
                        let end = raw.windows(4).rposition(|four| four == b"\r\n--").unwrap();
                        let name = if path.starts_with("/api/group") {
                            "group-picture"
                        } else {
                            "own-picture"
                        };
                        let url = shared.at(&format!("files/{name}"));
                        let picture = raw[start..end].to_vec();
                        state.files.insert(name.into(), picture);
                        let user = state.users.get_mut(&uid).unwrap();
                        if name == "own-picture" {
                            user.own.3.clone_from(&url);
                            user.own_pictures.insert(0, ("new".into(), url.clone()));
                        }
                        let group = user.groups.iter_mut();
                        for group in group.filter(|group| body["grid"] == group.id) {
                            group.avatar = url.to_string();
                        }
                        json!("")
                    } else if path.ends_with("/upload") {
                        state.take_piece(&uid, path, &body, &raw, &shared.url)
                    } else {
                        match state.act(&uid, path, &body) {
                            Some(data) => data,
                            None => return StatusCode::NOT_FOUND.into_response(),
                        }
                    }
                }
            };
            json!({"error_code": 0, "data": data})
        };
        (delay, lose, answer)
    };
    tokio::time::sleep(delay).await;
    if lose {
        return StatusCode::BAD_GATEWAY.into_response();
    }
    sealed_with(&key, &answer)
}

fn sealed_with(key: &SessionKey, inner: &Value) -> Response {
    Json(json!({"error_code": 0, "data": key.seal(inner.to_string().as_bytes())})).into_response()
}

async fn socket(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    if shared.lock().is_away {
        return StatusCode::BAD_GATEWAY.into_response();
    }
    let uid = cookie_user(&headers).unwrap();
    if shared.lock().users[&uid].refuse_sockets {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    upgrade.on_upgrade(move |socket| talk(shared, uid, socket))
}

async fn talk(shared: Arc<Shared>, uid: String, mut socket: WebSocket) {
    let (sender, mut outgoing) = mpsc::unbounded_channel();
    {
        let mut state = shared.lock();
        let user = state.users.get_mut(&uid).unwrap();
        user.connected += 1;
        let greeting = if user.expired {
            json!({"error_code": 600})
        } else {
            json!({"error_code": 0, "data": {"qCmds": [{"cmd": 510, "subCmd": 1}]}})
        };
        sender
            .send(Message::binary(encode_frame(1, 1, &greeting)))
            .unwrap();
        user.sockets.push(sender);
    }
    loop {
        tokio::select! {
            message = outgoing.recv() => {
                let Some(message) = message else { return }; // Dropped on purpose.
                if socket.send(message).await.is_err() { return }
            }
            message = socket.recv() => {
                let Some(Ok(message)) = message else { return };
                let Message::Binary(bytes) = message else { continue };
                let cmd = u16::from_le_bytes([bytes[1], bytes[2]]);
                if cmd == 590 || cmd == 592 {
                    let request: Value = serde_json::from_slice(&bytes[4..]).unwrap();
                    let mut state = shared.lock();
                    let user = state.users.get_mut(&uid).unwrap();
                    let answer = user.phone.as_mut().map(|phone| {
                        if cmd == 592 { phone.wake() } else { phone.answer(&request["data"]) }
                    }).unwrap_or_default();
                    user.tell(cmd, &json!({"err": 0}));
                    for control in answer.controls {
                        user.tell(601, &json!({"controls": [{"content": {"act_type": "transfer_sync2", "act": control.0,
                            "data": control.1.to_string().replace("$files", shared.at("files").as_str())}}]}));
                    }
                    state.files.extend(answer.files);
                }
                if (630..=633).contains(&cmd) {
                    let request: Value = serde_json::from_slice(&bytes[4..]).unwrap();
                    let mut state = shared.lock();
                    let user = state.users.get_mut(&uid).unwrap();
                    let answer = user.restore.hear(cmd, &request);
                    user.tell(cmd, &answer);
                }
                if (540..=545).contains(&cmd) {
                    let request: Value = serde_json::from_slice(&bytes[4..]).unwrap();
                    shared.lock().hear_of_secrets(&uid, cmd, &request);
                }
                if cmd == 510 {
                    let request: Value = serde_json::from_slice(&bytes[4..]).unwrap();
                    let page = {
                        let mut state = shared.lock();
                        let user = state.users.get_mut(&uid).unwrap();
                        user.pulled += 1;
                        queue_page(&user.queue, &request)
                    };
                    if socket.send(Message::binary(encode_frame(510, 1, &page))).await.is_err() { return }
                    if std::mem::take(&mut shared.lock().users.get_mut(&uid).unwrap().cut_after_first_page) { return }
                }
            }
        }
    }
}

/// Up to 20 messages after the one the client names.
fn queue_page(queue: &[Value], request: &Value) -> Value {
    let last = request["lastId"]
        .as_str()
        .and_then(|id| id.parse::<usize>().ok())
        .unwrap_or(0)
        .min(queue.len());
    let end = (last + 20).min(queue.len());
    json!({"error_code": 0, "data": {
        "msgs": queue[last..end], "more": u8::from(end < queue.len()), "lastActionId": end.to_string(),
    }})
}
