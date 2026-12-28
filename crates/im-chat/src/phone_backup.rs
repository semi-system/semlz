//! Makes a backup of what is here for the phone, which restores it. See docs/plans/2026-12-28-m8-the-last-four.md.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use im_crypto::backup::BackupKey;
use im_crypto::transfer::records::{bytes, number as numbered};
use im_model::{Attachment, ConversationId, ConversationKind, ErrorCode, MessageKind};
use im_store::IncomingMessage;
use im_transport::{AuthorizedSession, HttpClient, Method, Service};
use ruzstd::encoding::{CompressionLevel, compress_to_vec};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

use crate::parse::{id, number};
use crate::realtime::Outbox;
use crate::transfer::PhoneNews;

const ANNOUNCE: u16 = 630;
const OPEN: u16 = 631;
const RESTORE: u16 = 633;
const PATIENCE: Duration = Duration::from_secs(20);
const PIECE: usize = 3 << 20;
/// Ids that are asked about at a time.
const IDS: usize = 50;
/// How the service calls computers in a backup.
const COMPUTER: u64 = 3;
/// The person sees it on the phone.
const CRYPTO_VERSION: u32 = 1;
const FORMAT_VERSION: u32 = 1;

/// A backup that is being made.
pub struct ForPhone<'a> {
    http: &'a HttpClient,
    session: &'a AuthorizedSession,
    outbox: &'a Outbox,
    news: UnboundedReceiver<PhoneNews>,
    name: String,
    key: BackupKey,
    salt: String,
    path: PathBuf,
    file: File,
    sum: Sha256,
    packed: Packed,
    last: Option<ConversationId>,
    /// The ids that the phone uses. Empty for those that it cannot know.
    ids: HashMap<String, String>,
}

/// What is in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Packed {
    pub messages: u64,
    pub conversations: u64,
    /// What is of a kind that only the service can make, or of somebody it does not know.
    pub left_out: u64,
    size: u64,
    /// Before it was packed.
    original: u64,
}

impl<'a> ForPhone<'a> {
    /// Opens a session. The backup is made at `path`, and has to be handed over within half an hour.
    pub async fn begin(
        http: &'a HttpClient,
        session: &'a AuthorizedSession,
        outbox: &'a Outbox,
        mut news: UnboundedReceiver<PhoneNews>,
        path: &Path,
    ) -> Result<Self, ErrorCode> {
        let opened = ask(outbox, &mut news, OPEN, None).await?;
        let name = id(&opened["bkid"]).ok_or(ErrorCode::Internal)?;
        let nonce = opened["server_nonce"].as_str().unwrap_or_default();
        let nonce = BASE64.decode(nonce).map_err(|_| ErrorCode::Internal)?;
        if nonce.is_empty() {
            return Err(ErrorCode::Internal);
        }
        let salt = BackupKey::random_salt().map_err(|_| ErrorCode::Internal)?;
        Ok(Self {
            http,
            session,
            outbox,
            news,
            name,
            key: BackupKey::new(&nonce, &salt).map_err(|_| ErrorCode::Internal)?,
            salt: BASE64.encode(salt),
            path: path.to_owned(),
            file: File::create(path).map_err(|_| ErrorCode::Internal)?,
            sum: Sha256::new(),
            packed: Packed::default(),
            last: None,
            ids: HashMap::new(),
        })
    }

    /// Adds messages, which have to come one conversation after the other.
    pub async fn add(&mut self, messages: &[IncomingMessage]) -> Result<(), ErrorCode> {
        self.learn(messages).await?;
        for some in messages.chunk_by(|a, b| a.conversation == b.conversation) {
            let conversation = &some[0].conversation;
            let own = &*self.session.remote_uid;
            let records: Vec<_> = some
                .iter()
                .filter_map(|message| record(message, &self.ids, own))
                .collect();
            self.packed.left_out += (some.len() - records.len()) as u64;
            let Some(name) = partition(conversation, &self.ids).filter(|_| !records.is_empty())
            else {
                continue;
            };
            self.write(&chunk(&name, &records))?;
            self.packed.messages += records.len() as u64;
            if self.last.as_ref() != Some(conversation) {
                self.last = Some(conversation.clone());
                self.packed.conversations += 1;
            }
        }
        Ok(())
    }

    fn write(&mut self, chunk: &[u8]) -> Result<(), ErrorCode> {
        let small = compress_to_vec(chunk, CompressionLevel::Fastest);
        let sealed = self.key.seal(&small).map_err(|_| ErrorCode::Internal)?;
        let length = u32::try_from(sealed.len()).map_err(|_| ErrorCode::Internal)?;
        for part in [&length.to_le_bytes()[..], &sealed] {
            self.file.write_all(part).map_err(|_| ErrorCode::Internal)?;
            self.sum.update(part);
            self.packed.size += part.len() as u64;
        }
        self.packed.original += chunk.len() as u64;
        Ok(())
    }

    /// Finds out what the phone calls everyone who is named.
    async fn learn(&mut self, messages: &[IncomingMessage]) -> Result<(), ErrorCode> {
        let own = &*self.session.remote_uid;
        let mut unknown: Vec<String> = messages
            .iter()
            .flat_map(|message| named(message, own))
            .filter(|id| !id.is_empty() && !self.ids.contains_key(id))
            .collect();
        unknown.sort_unstable();
        unknown.dedup();
        for some in unknown.chunks(IDS) {
            let asked = json!({"noiseUids": json!(some).to_string()});
            let answer = self.http.call(
                self.session,
                Service::Profile,
                Method::Get,
                "/api/gid/encrypt",
                Some(&asked),
            );
            let answer = answer.await?;
            let found = |one: &String| id(&answer["data"][one]).or_else(|| id(&answer[one]));
            for one in some {
                self.ids.insert(one.clone(), found(one).unwrap_or_default());
            }
        }
        Ok(())
    }

    /// Uploads it and tells the phone, where somebody has to agree. `tell` hears how much is there of how much.
    pub async fn hand_over(
        mut self,
        computer: &str,
        mut tell: impl FnMut(u64, u64),
    ) -> Result<Packed, ErrorCode> {
        let packed = self.packed;
        if packed.messages == 0 {
            return Err(ErrorCode::NotFound);
        }
        self.file.flush().map_err(|_| ErrorCode::Internal)?;
        let sum = std::mem::take(&mut self.sum).finalize();
        let sum: String = sum.iter().map(|byte| format!("{byte:02x}")).collect();
        let about = json!({
            "pc_device_name": computer, "min_msg_ts": 0, "size": packed.size, "original_size": packed.original,
            "msg_count": packed.messages, "thread_count": packed.conversations, "crypto_version": CRYPTO_VERSION,
            "db_format_version": FORMAT_VERSION, "checksum": sum, "bkid": self.name, "client_salt": self.salt,
        });
        let announced = ask(self.outbox, &mut self.news, ANNOUNCE, Some(about)).await?;
        let name = id(&announced["bkid"]).unwrap_or(std::mem::take(&mut self.name));
        let mut file = File::open(&self.path).map_err(|_| ErrorCode::Internal)?;
        let count = packed.size.div_ceil(PIECE as u64);
        let mut done = 0;
        for place in 1..=count {
            tell(done, packed.size);
            let mut piece = Vec::with_capacity(PIECE);
            (&mut file)
                .take(PIECE as u64)
                .read_to_end(&mut piece)
                .map_err(|_| ErrorCode::Internal)?;
            let length = piece.len() as u64;
            let batch = json!({
                "last": i32::from(place == count), "chunk_id": place, "total_chunk": count, "size": packed.size,
            });
            let params = json!({"bkid": name, "batch_data": batch.to_string()});
            let path = "/api/backuppc2mb/upload";
            let piece = piece.into();
            self.http
                .upload_backup(self.session, path, &params, piece)
                .await?;
            done += length;
        }
        tell(done, packed.size);
        ask(self.outbox, &mut self.news, RESTORE, None).await?;
        log::info!(
            "a backup for the phone: {} messages, {} left out, {} bytes",
            packed.messages,
            packed.left_out,
            packed.size
        );
        Ok(packed)
    }
}

/// Asks over the connection, and waits for the answer.
async fn ask(
    outbox: &Outbox,
    news: &mut UnboundedReceiver<PhoneNews>,
    cmd: u16,
    data: Option<Value>,
) -> Result<Value, ErrorCode> {
    let mut body = json!({"reqId": format!("req_{cmd}")});
    if let Some(data) = data {
        body["data"] = data;
    }
    outbox.send(cmd, 0, body);
    let act = format!("backup {cmd}");
    let answer = async {
        while let Some(told) = news.recv().await {
            if told.act == act {
                return Some(told.data);
            }
        }
        None
    };
    let answer = timeout(PATIENCE, answer).await;
    let answer = answer
        .map_err(|_| ErrorCode::Timeout)?
        .ok_or(ErrorCode::Internal)?;
    match number(&answer["code"]).unwrap_or(0) {
        0 => Ok(answer["data"].clone()),
        code => {
            log::warn!("the backup was refused at {cmd} with {code}");
            Err(ErrorCode::Rejected)
        }
    }
}

/// Everyone whose id is in a message, as the service wants to be asked: groups begin with a `g`.
fn named(message: &IncomingMessage, own: &str) -> Vec<String> {
    let mut ids = vec![asked_as(&message.conversation), sender(message, own).into()];
    ids.extend(message.mentions.iter().map(|one| one.user_id.clone()));
    ids.extend(message.quote.iter().map(|quote| quote.sender_id.clone()));
    ids.extend(introduced(message).map(str::to_owned));
    ids
}

fn asked_as(conversation: &ConversationId) -> String {
    match conversation.kind {
        ConversationKind::Group => format!("g{}", conversation.remote_id),
        _ => conversation.remote_id.clone(),
    }
}

fn sender<'a>(message: &'a IncomingMessage, own: &'a str) -> &'a str {
    if message.outgoing {
        own
    } else {
        &message.sender_id
    }
}

/// The person on a contact card.
fn introduced(message: &IncomingMessage) -> Option<&str> {
    let is_card = message.kind == MessageKind::Contact;
    let card = message.attachment.as_ref().filter(|_| is_card)?;
    card.url.split_once("#uid=").map(|(_, id)| id)
}

fn real<'a>(ids: &'a HashMap<String, String>, id: &str) -> Option<&'a str> {
    ids.get(id).map(String::as_str).filter(|id| !id.is_empty())
}

fn partition(conversation: &ConversationId, ids: &HashMap<String, String>) -> Option<String> {
    let place = match conversation.kind {
        ConversationKind::Group => "group",
        _ => "oneone",
    };
    Some(format!("{place}/{}", real(ids, &asked_as(conversation))?))
}

fn chunk(partition: &str, records: &[Vec<u8>]) -> Vec<u8> {
    let mut inside = bytes(1, partition.as_bytes());
    for record in records {
        inside.extend(bytes(2, record));
    }
    [numbered(1, COMPUTER), bytes(2, &inside)].concat()
}

fn words(place: u64, text: &str) -> Vec<u8> {
    if text.is_empty() {
        Vec::new()
    } else {
        bytes(place, text.as_bytes())
    }
}

/// `None` for what cannot be told, or not in the name of whom.
fn record(message: &IncomingMessage, ids: &HashMap<String, String>, own: &str) -> Option<Vec<u8>> {
    if message.recalls.is_some() {
        return None;
    }
    let (kind, content, card) = content(message, ids)?;
    let mut beside = card.map(|card| bytes(1, &card)).unwrap_or_default();
    for mention in &message.mentions {
        let uid = match &*mention.user_id {
            "" => "-1",
            id => real(ids, id)?,
        };
        let part = [
            words(1, uid),
            numbered(2, mention.start.into()),
            numbered(3, mention.length.into()),
            numbered(4, u64::from(uid == "-1")),
        ];
        beside.extend(bytes(2, &part.concat()));
    }
    // Without the one who is answered, the words alone are better than nothing.
    if let Some(quote) = &message.quote
        && let Some(owner) = real(ids, &quote.sender_id)
    {
        let part = [
            words(2, owner),
            words(4, &quote.sender_name),
            numbered(5, quote.client_id.parse().unwrap_or(0)),
            numbered(6, quote.server_id.parse().unwrap_or(0)),
            words(7, &quote.text),
            numbered(8, kind_of_quoted(quote.kind)),
        ];
        beside.extend(bytes(4, &part.concat()));
    }
    let record = [
        words(1, real(ids, sender(message, own))?),
        numbered(2, message.client_id.unwrap_or(0)),
        // Sent, or seen.
        numbered(3, if message.outgoing { 3 } else { 5 }),
        numbered(4, kind),
        numbered(5, u64::try_from(message.ts_ms).ok()?),
        numbered(6, message.server_id.parse().unwrap_or(0)),
        words(7, &content),
        bytes(8, &beside),
    ];
    Some(record.concat())
}

/// The number of the kind in a backup, the words, and the card.
fn content(
    message: &IncomingMessage,
    ids: &HashMap<String, String>,
) -> Option<(u64, String, Option<Vec<u8>>)> {
    let usual = Attachment::default();
    let of = message.attachment.as_ref().unwrap_or(&usual);
    let body = &*message.body;
    let size = json!({"width": of.width, "height": of.height});
    let (kind, params, title, about) = match message.kind {
        MessageKind::Text => return Some((0, body.to_owned(), None)),
        MessageKind::Notice => return Some((20, body.to_owned(), None)),
        MessageKind::Photo => (3, size, body, ""),
        MessageKind::Voice => (
            6,
            json!({"m4a": of.url, "duration": of.duration_ms}),
            "",
            "",
        ),
        MessageKind::Video => {
            let params =
                json!({"width": of.width, "height": of.height, "duration": of.duration_ms});
            (19, params, "", body)
        }
        MessageKind::Gif => (23, size, "", ""),
        MessageKind::File => {
            let ending = of.name.rsplit_once('.').map_or("", |(_, ending)| ending);
            let params = json!({
                "fileSize": of.size.to_string(), "checksum": of.checksum, "fileExt": ending,
            });
            (22, params, &*of.name, "")
        }
        MessageKind::Sticker => {
            let sticker = of.sticker?;
            let card = [
                words(1, &sticker.style.to_string()),
                numbered(9, sticker.category.into()),
                numbered(10, sticker.id.into()),
            ];
            return Some((10, String::new(), Some(card.concat())));
        }
        MessageKind::Location => {
            let (_, place) = of.url.split_once("query=")?;
            let (north, east) = place.split_once(',')?;
            let params = json!({"latitude": north, "longitude": east});
            (18, params, "", &*of.name)
        }
        MessageKind::Link => (12, json!({"mediaTitle": of.name}), body, ""),
        MessageKind::Contact => {
            let person = real(ids, introduced(message)?)?;
            let (page, _) = of.url.split_once('#')?;
            let card = [
                words(3, "recommened.user"),
                words(4, person),
                words(5, &of.name),
                words(6, page),
                words(7, &of.thumb),
            ];
            return Some((12, String::new(), Some(card.concat())));
        }
        _ => return None,
    };
    let action = if message.kind == MessageKind::Link {
        "recommened.link"
    } else {
        ""
    };
    let card = [
        words(3, action),
        words(4, &params.to_string()),
        words(5, title),
        words(6, &of.url),
        words(7, &of.thumb),
        words(8, about),
    ];
    Some((kind, String::new(), Some(card.concat())))
}

/// The service has other numbers for them in a quote.
fn kind_of_quoted(kind: MessageKind) -> u64 {
    match kind {
        MessageKind::Photo => 32,
        MessageKind::Voice => 31,
        MessageKind::Sticker => 36,
        MessageKind::Link | MessageKind::Contact => 38,
        MessageKind::Video => 44,
        MessageKind::File => 46,
        MessageKind::Gif => 49,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use im_model::{Mention, Quote, StickerId};

    use super::*;
    use crate::transfer::read_backup;

    fn message(kind: MessageKind, body: &str, attachment: Option<Attachment>) -> IncomingMessage {
        IncomingMessage {
            conversation: ConversationId {
                kind: ConversationKind::Direct,
                remote_id: "2".into(),
            },
            server_id: "7001".into(),
            client_id: Some(1_700_000_000_123),
            sender_id: "2".into(),
            sender_name: String::new(),
            body: body.into(),
            kind,
            attachment,
            quote: None,
            mentions: vec![],
            styles: vec![],
            ts_ms: 1_700_000_000_000,
            outgoing: false,
            raw: None,
            live: false,
            recalls: None,
            lifetime_ms: 0,
        }
    }

    fn ids() -> HashMap<String, String> {
        ["1", "2", "3", "g9"]
            .map(|id| {
                (
                    id.to_owned(),
                    format!("noise-{}", id.trim_start_matches('g')),
                )
            })
            .into()
    }

    /// What our own reading of the phone's messages makes of it.
    fn again(message: &IncomingMessage) -> IncomingMessage {
        let ids = ids();
        let name = partition(&message.conversation, &ids).unwrap();
        let chunk = chunk(&name, &[record(message, &ids, "1").unwrap()]);
        let back = ids
            .iter()
            .map(|(id, noise)| (noise.clone(), id.trim_start_matches('g').to_owned()));
        read_backup(&chunk, &back.collect(), "1").remove(0)
    }

    #[test]
    fn what_goes_to_the_phone_can_be_read_like_what_comes_from_it() {
        let file = |url: &str, name: &str| Attachment {
            url: url.into(),
            name: name.into(),
            ..Attachment::default()
        };
        let sticker = Attachment {
            url: crate::sticker_url(2100),
            sticker: Some(StickerId {
                id: 2100,
                category: 11,
                style: 7,
            }),
            ..Attachment::default()
        };
        let document = Attachment {
            size: 99,
            checksum: "0123456789abcdef0123456789abcdef".into(),
            ..file("https://f.zdn.vn/a", "a.pdf")
        };
        let photo = Attachment {
            width: 300,
            height: 200,
            ..file("https://p.zdn.vn/a.jpg", "")
        };
        let place = file(
            "https://www.google.com/maps/search/?api=1&query=21.5,105.8",
            "Hà Nội",
        );
        let all = [
            message(MessageKind::Text, "Chào", None),
            message(MessageKind::Photo, "Biển", Some(photo)),
            message(
                MessageKind::Voice,
                "",
                Some(file("https://v.zdn.vn/a.m4a", "")),
            ),
            message(
                MessageKind::Video,
                "Xem đi",
                Some(file("https://v.zdn.vn/a.mp4", "")),
            ),
            message(
                MessageKind::Gif,
                "",
                Some(file("https://g.zdn.vn/a.gif", "")),
            ),
            message(MessageKind::File, "a.pdf", Some(document)),
            message(MessageKind::Sticker, "", Some(sticker)),
            message(MessageKind::Location, "Hà Nội", Some(place)),
            message(
                MessageKind::Link,
                "https://b.vn",
                Some(file("https://b.vn/", "Trang")),
            ),
            message(
                MessageKind::Contact,
                "Vy",
                Some(file("https://zalo.me/#uid=3", "Vy")),
            ),
            message(MessageKind::Notice, "Vy đã vào nhóm", None),
        ];
        for one in &all {
            let read = again(one);
            assert_eq!((read.kind, &read.body), (one.kind, &one.body));
            assert_eq!(read.attachment, one.attachment, "{:?}", one.kind);
            assert_eq!(
                (&read.server_id, read.client_id, read.ts_ms, &read.sender_id),
                (&one.server_id, one.client_id, one.ts_ms, &one.sender_id)
            );
        }
    }

    #[test]
    fn answers_and_names_go_along_and_our_own_are_ours() {
        let mut one = message(MessageKind::Text, "@Vy @All ừ", None);
        one.conversation = ConversationId {
            kind: ConversationKind::Group,
            remote_id: "9".into(),
        };
        one.outgoing = true;
        one.sender_id = "1".into();
        let mention = |user: &str, start, length| Mention {
            user_id: user.into(),
            start,
            length,
        };
        one.mentions = vec![mention("3", 0, 3), mention("", 4, 4)];
        one.quote = Some(Quote {
            kind: MessageKind::Text,
            server_id: "11".into(),
            client_id: "12".into(),
            sender_id: "3".into(),
            sender_name: "Vy".into(),
            text: "Đi đâu?".into(),
        });
        let read = again(&one);
        assert!(read.outgoing);
        assert_eq!(read.conversation, one.conversation);
        assert_eq!((read.mentions, read.quote), (one.mentions, one.quote));
    }

    #[test]
    fn what_cannot_be_told_is_left_out() {
        let ids = ids();
        let drawn = message(MessageKind::Drawn, "?", None);
        assert!(record(&drawn, &ids, "1").is_none());
        let mut stranger = message(MessageKind::Text, "a", None);
        stranger.sender_id = "4".into();
        assert!(record(&stranger, &ids, "1").is_none());
        stranger.conversation.remote_id = "4".into();
        assert!(partition(&stranger.conversation, &ids).is_none());
    }
}
