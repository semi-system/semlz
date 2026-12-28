//! Asks the phone for what was written before. See docs/protocol/transfer.md.

use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use im_crypto::archive::ArchiveKey;
use im_crypto::transfer::{Field, TransferKey, TransferSession, fields, pieces};
use im_model::{ErrorCode, ONLY_NUMBERED_HERE};
use im_store::IncomingMessage;
use im_transport::{AuthorizedSession, HttpClient, Method, Service};
use serde_json::{Map, Value, json};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::task::spawn_blocking;
use tokio::time::{Instant, sleep_until};
use url::Url;

use crate::android::Archives;
use crate::content::unfold;
use crate::parse::{id, number, parse_messages};
use crate::realtime::Outbox;

const ASK: u16 = 590;
const END: u16 = 591;
const WAKE: u16 = 592;
const NO_LIMIT: u32 = 0x7fff_ffff;
const BATCH: u32 = 2_000;
/// Conversations in one request.
const TOGETHER: usize = 30;
/// Ids that are turned back at a time.
const IDS: usize = 50;
/// Of one file and of what comes out of a piece. More than any phone sends.
const LARGEST: usize = 256 << 20;
const WITH_KEYS: i64 = 2;

/// How long to wait for the phone.
#[derive(Clone, Copy, Debug)]
pub struct Patience {
    /// Until it says anything, and until somebody has agreed.
    pub answer: Duration,
    /// Between two batches.
    pub batch: Duration,
    /// Until a phone that says nothing is asked in the way of Android as well. Others say something at once, even
    /// when they sleep.
    pub silence: Duration,
    /// While it packs an archive, after somebody has agreed.
    pub packing: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            answer: Duration::from_secs(120),
            batch: Duration::from_secs(60),
            silence: Duration::from_secs(6),
            packing: Duration::from_secs(600),
        }
    }
}

/// What the connection heard about a transfer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhoneNews {
    /// `answer` is what the server says to our own request.
    pub act: String,
    /// In the way of phones with Android.
    pub old: bool,
    pub data: Value,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TransferStep {
    /// The phone has not said anything yet.
    #[default]
    Calling,
    /// Somebody has to agree there.
    Asking,
    /// So many of these conversations are here, with so many messages.
    Receiving { done: u32, all: u32, messages: u32 },
}

/// Everything that a transfer needs from its account.
pub struct Phone<'a> {
    pub http: &'a HttpClient,
    pub session: &'a AuthorizedSession,
    pub outbox: &'a Outbox,
    pub news: UnboundedReceiver<PhoneNews>,
    pub patience: Patience,
    pub archives: &'a Archives,
    /// Gets the key to be kept for the next time.
    pub new_key: UnboundedSender<String>,
}

/// What a phone has to say to the first question.
enum Answer {
    Batches(Vec<Value>),
    /// It has Android, and this is its archive with what it says about it.
    Archive(Value, Box<ArchiveKey>, Vec<u8>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Person,
    Group,
}

struct Partition {
    /// With the id that the phone uses.
    name: String,
    last_ms: i64,
}

impl Phone<'_> {
    /// Hands everything since `from_ms` to `keep`, some conversations at a time, and tells how it goes.
    /// `Rejected` means that somebody said no on the phone, `Unavailable` that it cannot do it now, and
    /// `Timeout` that it did not answer.
    pub async fn hand_over(
        mut self,
        from_ms: i64,
        name: &str,
        mut tell: impl FnMut(TransferStep),
        keep: UnboundedSender<Vec<IncomingMessage>>,
    ) -> Result<(), ErrorCode> {
        tell(TransferStep::Calling);
        let ours = TransferKey::random().map_err(|_| ErrorCode::Internal)?;
        let everything = json!([{
            "partition": "", "from": from_ms, "to": 9_007_199_254_740_991_i64, "limit": NO_LIMIT,
        }]);
        let asked = json!({"type": "conversation", "priority": 0, "queries": everything});
        let found = match self.request(0, name, asked, &ours, &mut tell).await? {
            Found::Chunks(found) => found,
            Found::Archive(about, key, file) => {
                return self
                    .take_archive(&about, *key, file, from_ms, &mut tell, &keep)
                    .await;
            }
        };
        let mut partitions = Vec::new();
        for chunk in &found {
            read_conversations(chunk, &mut partitions).ok_or(ErrorCode::Internal)?;
        }
        log::info!("the phone has {} conversations", partitions.len());
        let mut ids = HashMap::new();
        let all = u32::try_from(partitions.len()).unwrap_or(u32::MAX);
        let (mut done, mut messages) = (0, 0);
        tell(TransferStep::Receiving {
            done,
            all,
            messages,
        });
        for (number, some) in partitions.chunks(TOGETHER).enumerate() {
            let queries = some.iter().map(|one| {
                json!({"partition": one.name, "from": from_ms, "to": one.last_ms, "limit": NO_LIMIT})
            });
            let asked =
                json!({"type": "message", "priority": 2, "queries": Value::from_iter(queries)});
            // Whatever has arrived before stays, if this fails.
            let found = self
                .request(number + 1, name, asked, &ours, &mut |_| {})
                .await?;
            let Found::Chunks(chunks) = found else {
                return Err(ErrorCode::Internal);
            };
            let read = spawn_blocking(move || {
                let mut read = Vec::new();
                for chunk in &chunks {
                    read_messages(chunk, &mut read)?;
                }
                Some(read)
            });
            let read = read.await.ok().flatten().ok_or(ErrorCode::Internal)?;
            let named = read.iter().flat_map(Told::ids).map(str::to_owned).collect();
            self.learn(&mut ids, named).await?;
            log_kinds(&read);
            let read = understand(&read, &ids, &self.session.remote_uid);
            messages += u32::try_from(read.len()).unwrap_or(0);
            keep.send(read).map_err(|_| ErrorCode::Internal)?;
            done += u32::try_from(some.len()).unwrap_or(0);
            tell(TransferStep::Receiving {
                done,
                all,
                messages,
            });
        }
        log::info!("{messages} messages from the phone");
        Ok(())
    }

    /// One question to the phone, and everything it hands over for it, opened and unpacked.
    async fn request(
        &mut self,
        number: usize,
        name: &str,
        mut asked: Value,
        ours: &TransferKey,
        tell: &mut impl FnMut(TransferStep),
    ) -> Result<Found, ErrorCode> {
        let once = TransferKey::random().map_err(|_| ErrorCode::Internal)?;
        let mut random = [0; 16];
        getrandom::fill(&mut random).map_err(|_| ErrorCode::Internal)?;
        let sync: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        asked["batchSize"] = json!(BATCH);
        let body = json!({
            "syncId": sync, "syncType": 0, "ek": BASE64.encode(once.public()), "ik": BASE64.encode(ours.public()),
            "toDevice": 0, "tempKey": "", "deviceName": name, "req": asked, "ver": 1, "ussidx": number,
        });
        say(self.outbox, ASK, &sync, body);
        // Only the first question finds out what kind of phone it is.
        let old = (number == 0).then_some(name);
        let answer = self.listen(&sync, old, tell).await;
        // The phone is always told, so that it does not wait for us.
        let reason = if matches!(answer, Ok(Answer::Batches(_))) {
            1
        } else {
            2
        };
        let end = json!({"syncId": sync, "toDevice": 0, "reason": reason});
        say(self.outbox, END, &sync, end);
        let batches = match answer? {
            Answer::Batches(batches) => batches,
            Answer::Archive(about, key, file) => return Ok(Found::Archive(about, key, file)),
        };
        let mut files = Vec::new();
        for batch in batches {
            let address = batch["msgUrl"].as_str().unwrap_or_default();
            if number_of(&batch, "err") != 0 || address.is_empty() {
                log::warn!(
                    "the phone left something out: code {}",
                    number_of(&batch, "err")
                );
                continue;
            }
            let with_keys = number_of(&batch, "batchType") == WITH_KEYS;
            files.push((with_keys, self.fetch(address).await?));
        }
        // Those with keys first: they open the others.
        files.sort_by_key(|(with_keys, _)| !with_keys);
        let keys = (ours.again(), once);
        let opened = spawn_blocking(move || open(&files, &keys.0, &keys.1)).await;
        opened.map_err(|_| ErrorCode::Internal)?.map(Found::Chunks)
    }

    /// Waits until the last batch is there, in the order of their numbers. With `old`, which is our name, a phone
    /// that says nothing is asked for an archive as well, and whatever comes first counts.
    async fn listen(
        &mut self,
        sync: &str,
        mut old: Option<&str>,
        tell: &mut impl FnMut(TransferStep),
    ) -> Result<Answer, ErrorCode> {
        let silent_until = Instant::now() + self.patience.silence;
        let mut key = None;
        let mut batches = BTreeMap::new();
        let mut last = None;
        let mut until = Instant::now() + self.patience.answer;
        let mut woken = false;
        let outbox = self.outbox;
        let wake = |woken: &mut bool| {
            if !std::mem::replace(woken, true) {
                say(outbox, WAKE, sync, json!({"syncId": sync, "toDevice": 0}));
            }
        };
        loop {
            let news = tokio::select! {
                news = self.news.recv() => Some(news.ok_or(ErrorCode::Network)?),
                () = sleep_until(silent_until), if old.is_some() => None,
                () = sleep_until(until) => return Err(ErrorCode::Timeout),
            };
            let refused = match &news {
                Some(news) if news.act == "answer" => number_of(&news.data, "code"),
                _ => 0,
            };
            if refused != 0 {
                log::warn!("the server refused the transfer with code {refused}");
            }
            if let (Some(name), true) = (old, news.is_none() || refused != 0) {
                old = None;
                log::info!("the phone is asked for an archive");
                match self.ask_for_archive(name).await {
                    Ok(made) => {
                        key = Some(made);
                        until = Instant::now() + self.patience.answer;
                        tell(TransferStep::Asking);
                        continue;
                    }
                    Err(error) if refused != 0 => return Err(error),
                    Err(error) => log::info!("no archive: {error:?}"),
                }
            } else if refused != 0 {
                return Err(ErrorCode::Unavailable);
            }
            let Some(news) = news.filter(|news| news.act != "answer") else {
                continue;
            };
            let data = news.data;
            if news.old {
                if key.is_none() {
                    continue;
                }
                match (&*news.act, number_of(&data, "user_action")) {
                    ("user_confirm", 1 | 3) => {
                        until = Instant::now() + self.patience.packing;
                        tell(TransferStep::Receiving {
                            done: 0,
                            all: 0,
                            messages: 0,
                        });
                    }
                    ("user_confirm", 0) => return Err(ErrorCode::Rejected),
                    ("user_confirm", _) => return Err(ErrorCode::Unavailable),
                    ("transfer_error", _) => {
                        let code = number_of(&data, "error_code");
                        log::info!("the phone says {}, code {code}", number_of(&data, "status"));
                        if code != 0 {
                            return Err(ErrorCode::Unavailable);
                        }
                    }
                    ("syncmsg_info", _) => {
                        let address = data["url"].as_str().filter(|url| !url.is_empty());
                        let Some(address) = address else { continue };
                        // The service also offers what a phone has packed long ago and nobody can fetch any more.
                        // The phone may only be asleep.
                        let Ok(file) = self.fetch(address).await else {
                            log::info!("the archive is gone, and the phone is woken");
                            until = Instant::now() + self.patience.answer;
                            tell(TransferStep::Calling);
                            wake(&mut woken);
                            continue;
                        };
                        if let Some(key) = key.take() {
                            return Ok(Answer::Archive(data, Box::new(key), file));
                        }
                    }
                    _ => {}
                }
                continue;
            }
            if data["syncId"] != sync {
                continue;
            }
            old = None;
            match &*news.act {
                "transfer_status" => {
                    let status = number_of(&data, "status");
                    log::info!("the phone says {status}");
                    until = Instant::now() + self.patience.batch;
                    match status {
                        2 => {
                            until = Instant::now() + self.patience.answer;
                            wake(&mut woken);
                        }
                        3 => {
                            until = Instant::now() + self.patience.answer;
                            tell(TransferStep::Asking);
                        }
                        6 | 7 => return Err(ErrorCode::Rejected),
                        8..=10 => return Err(ErrorCode::Unavailable),
                        _ => {}
                    }
                }
                "upload_batch" | "transfer_error" => {
                    let mut batch = data;
                    if news.act == "transfer_error" {
                        let code = [&batch["errorCode"], &batch["err"]];
                        let code = code.into_iter().find_map(number).unwrap_or(-1);
                        batch["err"] = json!(code);
                    }
                    let Some(place) = number(&batch["idx"]) else {
                        continue;
                    };
                    if batch["isLast"] == true || batch["isLast"] == 1 {
                        last = Some(place);
                    }
                    batches.insert(place, batch);
                    until = Instant::now() + self.patience.batch;
                    if last.is_some_and(|last| batches.len() as i64 > last) {
                        return Ok(Answer::Batches(batches.into_values().collect()));
                    }
                }
                _ => {}
            }
        }
    }

    pub(crate) async fn fetch(&self, address: &str) -> Result<Vec<u8>, ErrorCode> {
        let url = Url::parse(address).map_err(|_| ErrorCode::Internal)?;
        let mut bytes = Vec::new();
        let fetched = self.http.download(url, |piece, _| {
            bytes.extend_from_slice(piece);
            bytes.len() <= LARGEST
        });
        match fetched.await {
            Ok(200) => Ok(bytes),
            _ => Err(ErrorCode::Network),
        }
    }

    /// Finds out who is meant by ids that only the phone uses.
    async fn learn(
        &self,
        known: &mut HashMap<String, String>,
        mut unknown: Vec<String>,
    ) -> Result<(), ErrorCode> {
        unknown.retain(|id| !id.is_empty() && !known.contains_key(id));
        unknown.sort_unstable();
        unknown.dedup();
        for some in unknown.chunks(IDS) {
            let body = json!({"globalUids": json!(some).to_string()});
            let path = "/api/gid/decrypt";
            let answer = self.http.call(
                self.session,
                Service::Profile,
                Method::Get,
                path,
                Some(&body),
            );
            let answer = answer.await?;
            for one in some {
                // Without an answer it stays unknown, and is not asked about again.
                known.insert(one.clone(), id(&answer["data"][one]).unwrap_or_default());
            }
        }
        Ok(())
    }
}

/// The server wants a name for each request, and only answers those that have one.
fn say(outbox: &Outbox, cmd: u16, sync: &str, body: Value) {
    let name = format!("req_{cmd}_{sync}");
    outbox.send(cmd, 0, json!({"data": body, "reqId": name}));
}

/// What came of a question.
enum Found {
    Chunks(Vec<Vec<u8>>),
    Archive(Value, Box<ArchiveKey>, Vec<u8>),
}

fn number_of(value: &Value, name: &str) -> i64 {
    number(&value[name]).unwrap_or(0)
}

fn open(
    files: &[(bool, Vec<u8>)],
    ours: &TransferKey,
    once: &TransferKey,
) -> Result<Vec<Vec<u8>>, ErrorCode> {
    let damaged = |_| {
        log::warn!("what the phone sent cannot be opened");
        ErrorCode::Internal
    };
    let mut session = None;
    let mut chunks = Vec::new();
    for (with_keys, file) in files {
        for piece in pieces(file).map_err(damaged)? {
            let packed = if *with_keys {
                let (opened, packed) = TransferSession::open(piece, ours, once).map_err(damaged)?;
                session = Some(opened);
                packed
            } else {
                let session = session.as_ref().ok_or(ErrorCode::Internal)?;
                session.read(piece).map_err(damaged)?
            };
            if !packed.is_empty() {
                chunks.push(unpack(&packed).ok_or(ErrorCode::Internal)?);
            }
        }
    }
    Ok(chunks)
}

fn unpack(packed: &[u8]) -> Option<Vec<u8>> {
    let decoder = ruzstd::decoding::StreamingDecoder::new(packed).ok()?;
    let mut plain = Vec::new();
    let most = LARGEST as u64;
    decoder.take(most + 1).read_to_end(&mut plain).ok()?;
    (plain.len() as u64 <= most).then_some(plain)
}

/// What kinds of messages there are, and what they lack, but nothing of what they say.
pub(crate) fn log_kinds(told: &[Told]) {
    let mut kinds = BTreeMap::new();
    for one in told {
        let entry = &one.entry;
        let lacks = |name: &'static str| if id(&entry[name]).is_none() { name } else { "" };
        let shape = if entry["content"].is_object() {
            "object"
        } else {
            "text"
        };
        let kind = format!(
            "{} {shape} {}{}{}",
            entry["msgType"].as_str().unwrap_or("none"),
            lacks("msgId"),
            lacks("cliMsgId"),
            if one.sender.is_empty() { "sender" } else { "" }
        );
        *kinds.entry(kind).or_insert(0) += 1;
    }
    log::info!("{} messages told: {kinds:?}", told.len());
}

/// Records inside of `record` at that place.
fn inner(record: &[u8], place: u64) -> impl Iterator<Item = Option<&[u8]>> {
    fields(record).filter_map(move |field| match field {
        Ok((at, Field::Bytes(bytes))) if at == place => Some(Some(bytes)),
        Ok(_) => None,
        Err(_) => Some(None),
    })
}

fn read_conversations(chunk: &[u8], into: &mut Vec<Partition>) -> Option<()> {
    for record in inner(chunk, 2) {
        let (mut id, mut kind, mut last_ms) = (String::new(), 0, 0);
        for field in fields(record?) {
            match field.ok()? {
                (1, Field::Bytes(text)) => id = String::from_utf8_lossy(text).into_owned(),
                (2, Field::Number(number)) => kind = number,
                (4, Field::Number(number)) => last_ms = i64::try_from(number).ok()?,
                _ => {}
            }
        }
        let place = match kind {
            1 => "oneone",
            2 => "group",
            _ => continue,
        };
        into.push(Partition {
            name: format!("{place}/{id}"),
            last_ms,
        });
    }
    Some(())
}

/// A message with the ids of the phone.
pub(crate) struct Told {
    pub(crate) place: Place,
    pub(crate) conversation: String,
    pub(crate) sender: String,
    /// Like an entry of the server's queues, but without the ids of people.
    pub(crate) entry: Value,
}

impl Told {
    /// Of a contact card.
    fn introduced(&self) -> Option<&str> {
        let content = &self.entry["content"];
        let is_card = content["action"] == "recommened.user";
        is_card.then(|| content["params"].as_str()).flatten()
    }

    /// Everyone it names.
    fn ids(&self) -> impl Iterator<Item = &str> {
        let owner = self.entry["quote"]["ownerId"].as_str();
        let mentions = self.entry["mentions"].as_array().into_iter().flatten();
        let mentions = mentions.filter_map(|mention| mention["uid"].as_str());
        [&*self.conversation, &*self.sender]
            .into_iter()
            .chain(self.introduced())
            .chain(owner)
            .chain(mentions.filter(|id| *id != "-1"))
    }
}

/// The names of numbered fields, for a record that becomes JSON.
type Names = &'static [(u64, &'static str)];

const ATTACHED: Names = &[
    (1, "type"),
    (3, "action"),
    (4, "params"),
    (5, "title"),
    (6, "href"),
    (7, "thumb"),
    (8, "description"),
    (9, "catId"),
    (10, "id"),
    (11, "childnumber"),
];
const MENTIONED: Names = &[(1, "uid"), (2, "pos"), (3, "len"), (4, "type")];
const QUOTED: Names = &[
    (1, "attach"),
    (2, "ownerId"),
    (3, "ts"),
    (4, "fromD"),
    (5, "cliMsgId"),
    (6, "globalMsgId"),
    (7, "msg"),
    (8, "cliMsgType"),
];

fn to_json(record: &[u8], names: Names) -> Option<Value> {
    let mut whole = Map::new();
    for field in fields(record) {
        let (place, value) = field.ok()?;
        let Some((_, name)) = names.iter().find(|(at, _)| *at == place) else {
            continue;
        };
        let value = match value {
            Field::Number(number) => json!(number.cast_signed()),
            Field::Bytes(text) => json!(String::from_utf8_lossy(text)),
        };
        whole.insert((*name).to_owned(), value);
    }
    Some(Value::Object(whole))
}

fn read_messages(chunk: &[u8], into: &mut Vec<Told>) -> Option<()> {
    for partition in inner(chunk, 2) {
        let partition = partition?;
        let name = inner(partition, 1).next()??;
        let name = String::from_utf8_lossy(name);
        let (place, conversation) = match name.split_once('/')? {
            ("group", id) => (Place::Group, id),
            ("oneone", id) => (Place::Person, id),
            _ => continue,
        };
        for message in inner(partition, 2) {
            let (entry, sender) = read_message(message?)?;
            into.push(Told {
                place,
                conversation: conversation.to_owned(),
                sender,
                entry,
            });
        }
    }
    Some(())
}

fn read_message(record: &[u8]) -> Option<(Value, String)> {
    let mut sender = String::new();
    // Numbers that are 0 are left out.
    let mut entry = json!({"dName": "", "msgType": "webchat"});
    let mut content = Value::Null;
    let mut cards = Vec::new();
    for field in fields(record) {
        match field.ok()? {
            (1, Field::Bytes(text)) => sender = String::from_utf8_lossy(text).into_owned(),
            (2, Field::Number(number)) => entry["cliMsgId"] = json!(number),
            (4, Field::Number(number)) => {
                let kind = kind_of(number).map(|(name, _)| name.to_owned());
                entry["msgType"] = json!(kind.unwrap_or_else(|| format!("phone {number}")));
            }
            (5, Field::Number(number)) => entry["ts"] = json!(number),
            (6, Field::Number(number)) => entry["msgId"] = json!(number.cast_signed()),
            (7, Field::Bytes(text)) => content = json!(String::from_utf8_lossy(text)),
            (8, Field::Bytes(more)) => {
                for card in inner(more, 1) {
                    cards.push(to_json(card?, ATTACHED)?);
                }
                let mut mentions = Vec::new();
                for mention in inner(more, 2) {
                    mentions.push(to_json(mention?, MENTIONED)?);
                }
                if !mentions.is_empty() {
                    entry["mentions"] = Value::Array(mentions);
                }
                if let Some(quote) = inner(more, 4).next() {
                    let mut quote = to_json(quote?, QUOTED)?;
                    let kind = quote["cliMsgType"].as_u64().unwrap_or(0);
                    quote["cliMsgType"] = json!(kind_of(kind).map_or(1, |(_, usual)| usual));
                    entry["quote"] = quote;
                }
            }
            _ => {}
        }
    }
    Some((finished(entry, content, cards), sender))
}

/// A message of a phone with Android: its kind, its words, and its card if there is one.
pub(crate) fn dress(mut entry: Value, kind: u64, words: Value, card: Option<Value>) -> Value {
    let name = kind_of(kind).map(|(name, _)| name.to_owned());
    entry["msgType"] = json!(name.unwrap_or_else(|| format!("phone {kind}")));
    let mut card = card.unwrap_or_default();
    for name in ["quote", "mentions"] {
        if let Some(more) = card.get(name).filter(|more| !more.is_null()) {
            entry[name] = unfold(more);
        }
    }
    // A text with nothing but an answer or a name is still a text.
    let is_text = entry["msgType"] == "webchat";
    let cards = if is_text || card.is_null() {
        vec![]
    } else {
        // The one that a message as a whole is shown with may be named otherwise.
        for (usual, other) in [
            ("href", "url"),
            ("thumb", "thumbUrl"),
            ("description", "desc"),
        ] {
            if card[usual].is_null() && !card[other].is_null() {
                card[usual] = card[other].clone();
            }
        }
        vec![card]
    };
    finished(entry, words, cards)
}

/// Puts what stands beside the words where the server would have it.
fn finished(mut entry: Value, mut content: Value, mut cards: Vec<Value>) -> Value {
    if id(&entry["msgId"]).is_none_or(|id| id.starts_with('-')) {
        // Better with the number of its sender than not at all.
        entry["msgId"] = json!(format!("{ONLY_NUMBERED_HERE}{}", entry["cliMsgId"]));
    }
    if entry["msgType"] == OF_AN_OFFICE {
        let text = |card: &Value, name: &str| card[name].as_str().unwrap_or_default().to_owned();
        let titles: Vec<_> = cards.iter().map(|card| text(card, "title")).collect();
        let first = cards.first().cloned().unwrap_or_default();
        let has_page = text(&first, "href").starts_with("http");
        entry["msgType"] = json!(if has_page { "chat.link" } else { "chat.ecard" });
        cards = vec![json!({
            "title": titles.join("\n"), "href": first["href"], "thumb": first["thumb"],
            "description": first["description"],
        })];
    }
    if entry["msgType"] == "chat.undo" {
        // What was taken back stands in its own place.
        cards = vec![json!({"globalMsgId": entry["msgId"], "cliMsgId": entry["cliMsgId"]})];
    }
    // What stands beside a picture is in the message itself.
    if let Some(mut card) = cards.into_iter().next() {
        if card["title"].as_str().is_none_or(str::is_empty) && !unfold(&content).is_object() {
            card["title"] = content.clone();
        }
        content = card;
    } else if entry["msgType"] == "chat.ecard" && content.is_string() {
        content = json!({"title": content});
    }
    entry["content"] = content;
    entry
}

/// The phone counts the kinds in its own way: see docs/protocol/transfer.md. Beside the usual name is the
/// number that the server has for it where a message is quoted.
fn kind_of(number: u64) -> Option<(&'static str, u32)> {
    Some(match number {
        0 => ("webchat", 1),
        2 => ("chat.doodle", 37),
        3 | 4 | 31 => ("chat.photo", 32),
        6 => ("chat.voice", 31),
        10 => ("chat.sticker", 36),
        12 => ("chat.recommended", 38),
        15 => (OF_AN_OFFICE, 1),
        18 => ("chat.location.new", 1),
        19 => ("chat.video.msg", 44),
        20 | 21 => ("chat.ecard", 1),
        22 => ("share.file", 46),
        23 => ("chat.gif", 49),
        24 | 53 => ("chat.webcontent", 1),
        26 => ("group.poll", 1),
        36 => ("chat.undo", 1),
        _ => return None,
    })
}

/// Cards of companies: several, each with a title and an address.
const OF_AN_OFFICE: &str = "chat.list.action";

/// Puts the usual ids in, and reads the messages like all others. Those whose place nobody knows are
/// left out.
pub(crate) fn understand(
    told: &[Told],
    ids: &HashMap<String, String>,
    self_uid: &str,
) -> Vec<IncomingMessage> {
    let real = |id: &str| ids.get(id).filter(|id| !id.is_empty());
    let (mut people, mut groups) = (Vec::new(), Vec::new());
    for one in told {
        let (Some(conversation), Some(sender)) = (real(&one.conversation), real(&one.sender))
        else {
            continue;
        };
        let mut entry = one.entry.clone();
        entry["uidFrom"] = json!(sender);
        entry["idTo"] = json!(if one.place == Place::Group || sender == self_uid {
            conversation
        } else {
            self_uid
        });
        if let Some(owner) = entry["quote"]["ownerId"].as_str().and_then(real) {
            entry["quote"]["ownerId"] = json!(owner);
        }
        if let Some(person) = one.introduced().and_then(real) {
            entry["content"]["params"] = json!(person);
        }
        for mention in entry["mentions"].as_array_mut().into_iter().flatten() {
            if let Some(uid) = mention["uid"].as_str().and_then(real) {
                mention["uid"] = json!(uid);
            }
        }
        match one.place {
            Place::Person => people.push(entry),
            Place::Group => groups.push(entry),
        }
    }
    let data = json!({"msgs": people, "groupMsgs": groups});
    parse_messages(&data, self_uid, false)
}

/// For tests of the way back.
#[cfg(test)]
pub(crate) fn read_backup(
    chunk: &[u8],
    ids: &HashMap<String, String>,
    self_uid: &str,
) -> Vec<IncomingMessage> {
    let mut told = Vec::new();
    read_messages(chunk, &mut told).expect("whole records");
    understand(&told, ids, self_uid)
}

#[cfg(test)]
mod tests {
    use im_crypto::transfer::phone::{bytes, number};
    use im_model::MessageKind;

    use super::*;

    fn text(place: u64, value: &str) -> Vec<u8> {
        bytes(place, value.as_bytes())
    }

    fn message(sender: &str, id: u64, kind: u64, content: &str, more: &[u8]) -> Vec<u8> {
        let parts = [
            text(1, sender),
            number(2, id + 1),
            number(3, 5),
            number(4, kind),
            number(5, 1_700_000_000_000 + id),
            number(6, id),
            text(7, content),
            bytes(8, more),
        ];
        bytes(2, &parts.concat())
    }

    #[test]
    fn messages_of_the_phone_become_ordinary_ones() {
        let photo = [
            text(4, r#"{"width":300,"height":200}"#),
            text(6, "https://p.zdn.vn/a.jpg"),
            text(7, "https://p.zdn.vn/t.jpg"),
        ];
        let quote = [text(2, "noise-me"), number(6, 11), text(7, "Đi đâu?")];
        let mention = [text(1, "noise-me"), number(2, 0), number(3, 3)];
        let everyone = [text(1, "-1"), number(2, 4), number(3, 4)];
        let more = [
            bytes(2, &mention.concat()),
            bytes(2, &everyone.concat()),
            bytes(4, &quote.concat()),
        ];
        let person = [
            text(1, "oneone/noise-anh"),
            message("noise-me", 11, 0, "Đi đâu?", b""),
            message("noise-anh", 12, 3, "Biển", &bytes(1, &photo.concat())),
            message("noise-anh", 13, 99, "?", b""),
        ];
        let group = [
            text(1, "group/noise-9"),
            message("noise-anh", 14, 0, "@Tôi @All ừ", &more.concat()),
            message("nobody", 15, 0, "x", b""),
        ];
        let chunk = [
            number(1, 1),
            bytes(2, &person.concat()),
            bytes(2, &group.concat()),
        ];
        let mut told = Vec::new();
        read_messages(&chunk.concat(), &mut told).unwrap();
        let ids = [
            ("noise-me", "1"),
            ("noise-anh", "2"),
            ("noise-9", "9"),
            ("nobody", ""),
        ];
        let ids = ids.map(|(a, b)| (a.to_owned(), b.to_owned())).into();
        let read = understand(&told, &ids, "1");
        let short: Vec<_> = read
            .iter()
            .map(|m| {
                (
                    &*m.conversation.remote_id,
                    &*m.sender_id,
                    m.kind,
                    &*m.body,
                    m.outgoing,
                )
            })
            .collect();
        assert_eq!(
            short[..2],
            [
                ("2", "1", MessageKind::Text, "Đi đâu?", true),
                ("2", "2", MessageKind::Photo, "Biển", false),
            ]
        );
        assert_eq!(read[2].kind, MessageKind::Unsupported);
        assert_eq!(short.len(), 4, "whoever cannot be named is left out");
        assert_eq!(read[1].attachment.as_ref().unwrap().width, 300);
        let answer = &read[3];
        assert_eq!((&*answer.conversation.remote_id, answer.live), ("9", false));
        let mentioned: Vec<_> = answer.mentions.iter().map(|m| &*m.user_id).collect();
        assert_eq!(mentioned, ["1", ""]);
        let quote = answer.quote.as_ref().unwrap();
        assert_eq!((&*quote.sender_id, &*quote.server_id), ("1", "11"));
        // Damaged records are noticed.
        let whole = chunk.concat();
        assert!(read_messages(&whole[..whole.len() - 1], &mut Vec::new()).is_none());
    }
    /// One message of a person, as it would come from the server.
    fn read_one(id: u64, kind: u64, content: &str, cards: &[&[Vec<u8>]]) -> IncomingMessage {
        let cards: Vec<u8> = cards
            .iter()
            .flat_map(|card| bytes(1, &card.concat()))
            .collect();
        let record = message("noise-anh", id, kind, content, &cards);
        let chunk = bytes(2, &[text(1, "oneone/noise-anh"), record].concat());
        let mut told = Vec::new();
        read_messages(&chunk, &mut told).unwrap();
        let ids = [("noise-me", "1"), ("noise-anh", "2"), ("noise-vy", "3")];
        let ids = ids.map(|(a, b)| (a.to_owned(), b.to_owned())).into();
        understand(&told, &ids, "1").remove(0)
    }

    #[test]
    fn the_phone_has_numbers_of_its_own_for_kinds() {
        let title = |title: &str| text(5, title);
        let page = |url: &str| text(6, url);
        let sticker = [number(9, 11), number(10, 2100), text(1, "7")];
        let read = read_one(5, 10, "", &[&sticker]);
        assert_eq!(read.attachment.unwrap().sticker.unwrap().id, 2100);
        let place = [text(4, r#"{"lat":21.0,"lo":"105.8"}"#), text(8, "Hà Nội")];
        assert_eq!(read_one(5, 18, "", &[&place]).kind, MessageKind::Location);
        let file = [
            title("a.pdf"),
            page("https://f.zdn.vn/a"),
            text(4, r#"{"fileSize":"9"}"#),
        ];
        assert_eq!(read_one(5, 22, "", &[&file]).kind, MessageKind::File);
        let person = [text(3, "recommened.user"), title("Vy"), text(4, "noise-vy")];
        let card = read_one(5, 12, "", &[&person]).attachment.unwrap();
        assert!(card.url.ends_with("#uid=3"), "{}", card.url);
        let offers = [
            &[title("Khuyến mãi"), page("https://shop.vn/a")][..],
            &[title("Hàng mới")],
        ];
        let office = read_one(5, 15, "", &offers);
        assert_eq!(
            (office.kind, &*office.body),
            (MessageKind::Link, "Khuyến mãi\nHàng mới")
        );
        let told = read_one(5, 20, "Vy đã vào nhóm", &[]);
        assert_eq!(
            (told.kind, &*told.body),
            (MessageKind::Notice, "Vy đã vào nhóm")
        );
        let gone = read_one(5, 36, "", &[]);
        assert_eq!(gone.recalls.unwrap().server_id.as_deref(), Some("5"));
    }

    #[test]
    fn a_message_without_a_number_of_the_server_keeps_that_of_its_sender() {
        assert_eq!(read_one(0, 0, "a", &[]).server_id, "c1");
    }
}
