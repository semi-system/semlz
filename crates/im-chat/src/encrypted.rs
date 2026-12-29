//! What is said to the service about end-to-end encrypted conversations, and the form of their messages. The keys and
//! sessions themselves are in `im_crypto::signal`. See docs/plans/2026-12-28-m8-the-last-four.md.
//!
//! A message is sealed once for every device: those of the other person, and our own others.

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use im_crypto::attached::{put_together, take_apart};
use im_crypto::signal::{Bundle, Identity, Kind, PreKey, Sealed};
use im_model::{Attachment, Content, ErrorCode, MessageKind, Upload};
use im_transport::{AuthorizedSession, HttpClient, Method, Service};
use serde_json::{Value, json};

use crate::SendOutcome;
use crate::content::{kind_number, parse_stored, unfold};
use crate::links::site;
use crate::parse::{id, number};
use crate::phone_backup::global_ids;
use crate::send::{Outgoing, add, at_the_server, looks, small_picture, wire_id};

/// How the service numbers the devices of a person.
pub const PHONE: u32 = 0;
pub const COMPUTER: u32 = 2;

pub const SUBMIT_KEYS: u16 = 540;
pub const ASK_KEYS: u16 = 541;
pub const MORE_KEYS: u16 = 542;
pub const BEGIN: u16 = 543;
pub const ACKNOWLEDGE: u16 = 544;
pub const PROCESSED: u16 = 545;

/// Stands before an id that means the same person for everyone, and nothing to the rest of the service.
/// [`person_behind`](crate::person_behind) finds out who it is.
pub(crate) const GLOBAL: &str = "global:";

/// Everything of a message that was sealed for one device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForDevice {
    pub person: String,
    pub device: u32,
    /// Of that device, when the session began.
    pub registration: u32,
    /// Each word sealed by itself, in their order. An empty one stays empty.
    pub texts: Vec<String>,
}

/// A session that somebody else has begun, or the answer to ours.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Begun {
    pub event: String,
    pub person: String,
    pub device: u32,
    pub ts: i64,
    /// Sealed, or empty if it did not work there.
    pub text: String,
}

/// How something sealed stands in its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum How {
    Whole,
    /// Only the key behind the address is sealed.
    Key,
    /// Four bytes, the lowest first.
    Number,
}

/// What a sealed message says about itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SealedEntry {
    /// `None` for ourselves.
    pub from: Option<String>,
    pub device: u32,
    /// Each of them sealed by itself.
    pub texts: Vec<String>,
    /// Where in the entry they stand.
    places: Vec<(&'static str, How)>,
    entry: Value,
}

fn key(id: u32, key: &[u8; 33]) -> Value {
    json!({"id": id, "key": BASE64.encode(key)})
}

fn keys(once: &[PreKey]) -> Value {
    let once = once.iter();
    once.map(|one| key(one.id, &one.keys.public())).collect()
}

/// The keys of this computer. Sessions of before are over then.
pub fn new_keys(us: &Identity, signed: &PreKey, signature: &[u8; 64], once: &[PreKey]) -> Value {
    json!({"delSS": 1, "key": {
        "deviceId": COMPUTER,
        "preKey": {
            "iKey": key(us.registration, &us.keys.public()),
            "signature": BASE64.encode(signature),
            "spKey": key(signed.id, &signed.keys.public()),
        },
        "opKeys": keys(once),
    }})
}

/// More one-time keys, when those at the service run out.
pub fn more_keys(us: &Identity, once: &[PreKey]) -> Value {
    json!({"deviceId": COMPUTER, "id": us.registration, "opKeys": keys(once)})
}

/// Asks for the keys of every device of a person.
pub fn whose_keys(person: &str) -> Value {
    json!({
        "uids": [{"uid": person, "deviceId": -1}], "isReInit": 0, "msgInfoNoti": 1, "isAutoUpgrade": 0,
    })
}

/// The answer to it. A device whose keys make no sense is left out.
pub fn read_bundles(answer: &Value, person: &str) -> Vec<(u32, Bundle)> {
    let devices = answer["data"][person].as_array().into_iter().flatten();
    let read = devices.filter_map(|device| {
        let small = |value: &Value| u32::try_from(number(value)?).ok();
        let point = |value: &Value| -> Option<[u8; 33]> {
            BASE64.decode(value.as_str()?).ok()?.try_into().ok()
        };
        let pre = &device["preKey"];
        let signature = BASE64.decode(pre["signature"].as_str()?).ok()?;
        let once = &device["opKeys"][0];
        let bundle = Bundle {
            registration: small(&pre["iKey"]["id"])?,
            identity: point(&pre["iKey"]["key"])?,
            signed: (small(&pre["spKey"]["id"])?, point(&pre["spKey"]["key"])?),
            signature: signature.try_into().ok()?,
            once: small(&once["id"]).zip(point(&once["key"])),
        };
        Some((small(&device["deviceId"])?, bundle))
    });
    read.collect()
}

/// Told in the first words of a session: which other devices we have.
pub fn our_devices(others: &[u32]) -> String {
    json!({"subDevice": others}).to_string()
}

pub fn begin(person: &str, sealed: &[(u32, String)]) -> Value {
    let data = sealed.iter();
    let data = data.map(|(device, text)| json!({"deviceId": device, "data": text}));
    json!({"type": 1, "uidTo": person, "data": Value::from_iter(data)})
}

/// Answers a session that somebody has begun. Without words it did not work here.
pub fn acknowledge(of: &Begun, text: Option<&str>, registration: u32) -> Value {
    let mut about = json!({"deviceId": of.device, "ts": of.ts});
    match text {
        Some(text) => about["data"] = json!(text),
        None => about["iid"] = json!(registration),
    }
    json!({"type": i32::from(text.is_some()), "uidTo": of.person, "data": [about]})
}

/// The service does not have to tell us of it again.
pub fn processed(cmd: u16, of: &Begun) -> Value {
    json!({"queueName": "", "info": [{
        "gid": of.event, "cmd": cmd, "subCmd": 0, "sid": of.person, "deviceId": of.device,
    }]})
}

/// What comes with [`BEGIN`] and [`ACKNOWLEDGE`].
pub fn read_begun(data: &Value) -> Vec<Begun> {
    let all = data["eesession"].as_array().into_iter().flatten();
    let read = all.filter_map(|one| {
        Some(Begun {
            event: id(&one["msgId"]).unwrap_or_default(),
            person: id(&one["uidFrom"])?,
            device: u32::try_from(number(&one["deviceId"])?).ok()?,
            ts: number(&one["ts"]).unwrap_or(0),
            text: one["data"].as_str().unwrap_or_default().to_owned(),
        })
    });
    read.collect()
}

/// As it goes over the wire: a number for the kind, and the bytes.
pub fn wrap(sealed: &Sealed) -> String {
    let mut whole = vec![sealed.number()];
    whole.extend(&sealed.bytes);
    BASE64.encode(whole)
}

/// Whether this can only be something sealed, for texts that come without saying so: the bytes of Signal begin with
/// their version and the public key of the sender.
pub(crate) fn looks_sealed(text: &str) -> bool {
    const KEY: [u8; 2] = [0x21, 0x05]; // How long it is, and of which kind.
    let Some(sealed) = unwrap(text.trim()) else {
        return false;
    };
    let Some((0x33, fields)) = sealed.bytes.split_first() else {
        return false;
    };
    let begins = &fields[..fields.len().min(12)];
    match sealed.kind {
        Kind::Usual => begins.get(1..3) == Some(&KEY),
        Kind::First => begins.windows(2).any(|two| two == KEY),
    }
}

pub fn unwrap(text: &str) -> Option<Sealed> {
    let whole = BASE64.decode(text).ok()?;
    let (kind, bytes) = whole.split_first()?;
    let kind = match kind {
        // Computers write 1, and phones 2.
        1 | 2 => Kind::Usual,
        3 => Kind::First,
        _ => return None,
    };
    Some(Sealed {
        kind,
        bytes: bytes.to_vec(),
    })
}

/// What is sealed of each kind of message, the most important first.
fn places(entry: &Value) -> Option<&'static [(&'static str, How)]> {
    use How::{Key, Number, Whole};
    Some(match entry["msgType"].as_str()? {
        // The text is inside if parts of it look different.
        "webchat" => &[
            ("/content", Whole),
            ("/content/title", Whole),
            ("/content/params", Whole),
            ("/quote/msg", Whole),
            ("/quote/fromD", Whole),
            ("/quote/attach", Whole),
        ],
        "chat.photo" => &[
            ("/content/href", Key),
            ("/content/params", Whole),
            ("/content/thumb", Key),
            ("/content/title", Whole),
            ("/content/description", Whole),
        ],
        "share.file" => &[
            ("/content/href", Key),
            ("/content/params", Whole),
            ("/content/title", Whole),
            ("/content/thumb", Key),
        ],
        "chat.video.msg" => &[
            ("/content/href", Key),
            ("/content/params", Whole),
            ("/content/thumb", Key),
            ("/content/title", Whole),
        ],
        "chat.voice" | "chat.doodle" => &[("/content/href", Key), ("/content/params", Whole)],
        "chat.gif" => &[
            ("/content/href", Whole),
            ("/content/params", Whole),
            ("/content/title", Whole),
            ("/content/thumb", Whole),
        ],
        "chat.sticker" => &[
            ("/content/id", Number),
            ("/content/catId", Number),
            ("/content/type", Number),
        ],
        "chat.location.new" => &[
            ("/content/params", Whole),
            ("/content/description", Whole),
            ("/content/title", Whole),
        ],
        "chat.recommended" if entry["content"]["action"] == "recommened.link" => &[
            ("/content/href", Whole),
            ("/content/params", Whole),
            ("/content/title", Whole),
            ("/content/thumb", Whole),
            ("/content/description", Whole),
        ],
        "chat.recommended" => &[
            ("/content/title", Whole),
            ("/content/thumb", Whole),
            ("/content/href", Whole),
            ("/content/description", Whole),
        ],
        _ => return None,
    })
}

/// Some of the sealed words went through an address and were written for one.
fn from_address(text: &str) -> String {
    let text = text.replace("%2B", "+").replace("%2F", "/");
    text.replace("%2b", "+")
        .replace("%2f", "/")
        .replace("%3D", "=")
        .replace("%3d", "=")
}

/// Reads the original of a message that is sealed. `None` if it is of a kind that we cannot open.
pub fn read_sealed(raw: &str) -> Option<SealedEntry> {
    let mut entry: Value = serde_json::from_str(raw).ok()?;
    // Whoever writes in a form that we cannot know yet says so.
    if number(&unfold(&entry["e2eeExt"])["compat_version"]).is_some_and(|version| version > 0) {
        return None;
    }
    entry["content"] = match entry["content"].take() {
        Value::String(text) if text.starts_with('{') => unfold(&json!(text)),
        content => content,
    };
    entry["quote"] = unfold(&entry["quote"]);
    let sealed = |(place, how): &(&'static str, How)| {
        let text = entry.pointer(place)?.as_str()?;
        let key = take_apart(text).filter(|_| *how == How::Key);
        let (text, how) = match key {
            Some((_, key)) => (key, How::Key),
            // The address itself is sealed if it does not look like one.
            None if text.starts_with("http") => return None,
            None if *how == How::Key => (text, How::Whole),
            None => (text, *how),
        };
        (!text.is_empty()).then(|| ((*place, how), from_address(text)))
    };
    let places = places(&entry)?;
    let main = places[0].0;
    let (places, texts): (Vec<_>, Vec<_>) = places.iter().filter_map(sealed).unzip();
    if !places.first()?.0.starts_with(main) {
        return None;
    }
    let from = id(&entry["uidFrom"]);
    let device = number(&entry["paramsExt"]["platformType"]);
    Some(SealedEntry {
        from,
        device: device.map_or(Some(PHONE), |device| u32::try_from(device).ok())?,
        texts,
        places,
        entry,
    })
}

impl SealedEntry {
    /// The message as if it had come in the open. What could not be opened is `None` in `plain`; only the first is
    /// needed.
    pub fn with(mut self, plain: &[Option<Vec<u8>>]) -> Option<Content> {
        plain.first()?.as_ref()?;
        for ((place, how), plain) in self.places.iter().zip(plain) {
            let place = self.entry.pointer_mut(place)?;
            let text = plain
                .as_deref()
                .and_then(|plain| str::from_utf8(plain).ok());
            *place = match how {
                How::Whole => json!(text),
                How::Key => {
                    let address = place
                        .as_str()
                        .and_then(take_apart)
                        .map(|(address, _)| address);
                    json!(
                        address
                            .zip(text)
                            .map(|(address, key)| put_together(address, key))
                    )
                }
                How::Number => {
                    let bytes = plain.as_deref().and_then(|plain| plain.try_into().ok());
                    json!(bytes.map(u32::from_le_bytes))
                }
            };
        }
        if self.entry["quote"]["msg"].is_null() {
            self.entry["quote"] = Value::Null;
        }
        let is_film = self.entry["msgType"] == "chat.video.msg";
        let content = &mut self.entry["content"];
        if is_film && content["description"].is_null() {
            content["description"] = content["title"].take();
        }
        let action = self.entry["content"]["action"].as_str().unwrap_or_default();
        let is_person = !matches!(
            action,
            "recommened.link" | "recommened.vip" | "recommened.stickerset"
        );
        if self.entry["msgType"] == "chat.recommended" && is_person {
            let content = &mut self.entry["content"];
            let who = id(&unfold(&content["description"])["gUid"]);
            content["action"] = json!("recommened.user");
            content["params"] = json!(who.map(|who| format!("{GLOBAL}{who}")));
        }
        self.entry["isE2EE"] = json!(0);
        // What else was sealed is not opened yet.
        for beside in ["mentions", "reference"] {
            self.entry[beside] = Value::Null;
        }
        parse_stored(&self.entry.to_string())
    }
}

/// Something of a message that is sealed by itself.
struct Word {
    name: &'static str,
    plain: Vec<u8>,
    /// The address that the sealed key goes behind.
    address: Option<String>,
}

/// A message before it is sealed for each device.
pub struct Parcel {
    /// The end of the address it goes to.
    kind: &'static str,
    words: Vec<Word>,
    /// What everybody may see.
    open: Value,
    /// The number of its kind, if it is one that is passed on. Then everything else goes inside.
    passed_on: Option<u32>,
}

impl Parcel {
    fn new(kind: &'static str, open: Value) -> Self {
        Self {
            kind,
            words: Vec::new(),
            open,
            passed_on: None,
        }
    }

    fn passed_on(number: u32, open: Value) -> Self {
        Self {
            passed_on: Some(number),
            ..Self::new("forward", open)
        }
    }

    fn with(mut self, name: &'static str, plain: impl Into<Vec<u8>>) -> Self {
        self.words.push(Word {
            name,
            plain: plain.into(),
            address: None,
        });
        self
    }

    /// `None` if the file behind it is not sealed: then everybody could read it.
    fn with_key(mut self, name: &'static str, address: &str) -> Option<Self> {
        let (address, key) = take_apart(address)?;
        self.words.push(Word {
            name,
            plain: key.into(),
            address: Some(address.to_owned()),
        });
        Some(self)
    }

    /// What has to be sealed, in this order.
    pub fn words(&self) -> impl Iterator<Item = &[u8]> {
        self.words.iter().map(|word| &*word.plain)
    }

    /// `None` if it is of a kind that cannot be sealed.
    pub async fn pack(
        http: &HttpClient,
        session: &AuthorizedSession,
        message: &Outgoing<'_>,
    ) -> Result<Option<Self>, ErrorCode> {
        let (content, quoted) = (message.content, message.quoted);
        let words = &*content.body;
        let Some(file) = &content.attachment else {
            if content.kind != MessageKind::Text {
                return Ok(None);
            }
            let looks = looks(content).unwrap_or_default();
            let Some(quote) = &content.quote else {
                let text = Self::new("sms", json!({}));
                return Ok(Some(
                    text.with("message", words).with("textProperties", looks),
                ));
            };
            let who = std::slice::from_ref(&quote.sender_id);
            let who = global_ids(http, session, who).await?.remove(0);
            let picture = small_picture(quote, quoted).filter(|_| quote.kind != MessageKind::Text);
            let known = Some(quote.server_id.as_str()).filter(|id| !id.is_empty());
            let open = json!({
                "qmsgId": known.unwrap_or("1"), "qmsgCliId": quote.client_id, "qmsgType": kind_number(quote.kind),
                "qmsgTs": quoted.map_or(0, |row| row.ts_ms),
            });
            let answer = Self::new("quote", open).with("message", words);
            return Ok(Some(
                answer
                    .with("textProperties", looks)
                    .with("qmsg", &*quote.text)
                    .with("qmsgOwnerDName", &*quote.sender_name)
                    .with("qmsgOwner", who)
                    .with("qmsgAttach", picture.unwrap_or_default()),
            ));
        };
        let served = message.upload.cloned().or_else(|| at_the_server(message));
        if let (MessageKind::Contact, Some(card)) = (content.kind, &served) {
            let who = std::slice::from_ref(&card.id);
            let who = global_ids(http, session, who).await?.remove(0);
            let about = json!({"gUid": who, "qrCodeUrl": card.url}).to_string();
            let open = json!({"action": "recommened.user"});
            return Ok(Some(
                Self::passed_on(6, open)
                    .with("title", words)
                    .with("thumb", &*file.thumb)
                    .with("desc", about)
                    .with("href", &*card.url),
            ));
        }
        Ok(Self::pack_file(content, file, served.as_ref()))
    }

    fn pack_file(content: &Content, file: &Attachment, served: Option<&Upload>) -> Option<Self> {
        let words = &*content.body;
        let size = json!({"width": file.width, "height": file.height});
        Some(match content.kind {
            MessageKind::Sticker => {
                let sticker = file.sticker?;
                Self::new("sticker", json!({}))
                    .with("stickerId", sticker.id.to_le_bytes())
                    .with("cateId", sticker.category.to_le_bytes())
                    .with("type", sticker.style.to_le_bytes())
            }
            MessageKind::Gif => {
                let mut open = json!({"msg": "", "type": 0, "action": "recommend.gif"});
                add(&mut open, size.clone());
                Self::new("gif", open)
                    .with("href", &*file.url)
                    .with("prmE2EE", size.to_string())
                    .with("thumb", &*file.thumb)
            }
            MessageKind::Link => Self::new("link", json!({"type": 0, "mentionInfo": ""}))
                .with("msg", words)
                .with("href", &*file.url)
                .with("src", site(&file.url))
                .with("title", &*file.name)
                .with("thumb", &*file.thumb)
                .with(
                    "prmE2EE",
                    json!({"mediaTitle": file.name, "src": site(&file.url)}).to_string(),
                ),
            MessageKind::Photo => {
                let served = served?;
                let together = file.album_count > 1;
                let mut inside = size.clone();
                add(
                    &mut inside,
                    json!({"hd": served.best, "hdUrl": served.best, "rawUrl": served.url}),
                );
                let mut open = json!({
                    "photoId": wire_id(&served.id), "hdSize": file.size.to_string(), "zsource": -1, "ttl": 0,
                });
                add(&mut open, size);
                if together {
                    add(
                        &mut inside,
                        json!({
                            "is_group_layout": 1, "group_layout_id": file.album, "id_in_group": file.album_place,
                            "total_item_in_group": file.album_count,
                        }),
                    );
                    let group = json!({"groupMediaMsg": {"groupLayoutId": file.album}});
                    add(
                        &mut open,
                        json!({
                            "isGroupLayout": 1, "groupLayoutId": file.album, "idInGroup": file.album_place,
                            "totalItemInGroup": file.album_count, "extMsgProp": group.to_string(),
                        }),
                    );
                }
                Self::new("photo", open)
                    // Words that belong to several pictures are a message of their own.
                    .with("desc", if together { "" } else { words })
                    .with("prmE2EE", inside.to_string())
                    .with_key("thumbUrl", &served.thumb)?
                    .with_key("normalUrl", &served.url)?
                    .with_key("hdUrl", &served.best)?
                    .with_key("rawUrl", &served.url)?
            }
            MessageKind::File => {
                let served = served?;
                let ending = file.name.rsplit_once('.').map_or("", |(_, ending)| ending);
                let inside = json!({
                    "fileSize": file.size, "checksum": served.checksum, "checksumSha": "",
                    "fileExt": ending.to_lowercase(), "fdata": "{}", "fType": 1,
                });
                Self::new(
                    "file",
                    json!({"fileId": served.id, "zsource": -1, "ttl": 0}),
                )
                .with_key("fileUrl", &served.url)?
                .with("prmE2EE", inside.to_string())
                .with("fileName", &*file.name)
            }
            MessageKind::Video => {
                let served = served?;
                let inside = json!({
                    "video_width": file.width, "video_height": file.height, "duration": file.duration_ms,
                    "fileSize": file.size, "video_rotation": 0,
                });
                Self::passed_on(5, json!({}))
                    .with("title", words)
                    .with_key("videoUrl", &served.url)?
                    .with_key("thumbUrl", &served.thumb)?
                    .with("prmE2EE", inside.to_string())
            }
            MessageKind::Voice => {
                let served = served?;
                let inside = json!({
                    "m4a": served.best, "duration": file.duration_ms, "fileSize": file.size,
                });
                Self::passed_on(3, json!({}))
                    .with_key("voiceUrl", &served.url)?
                    .with("prmE2EE", inside.to_string())
            }
            _ => return None,
        })
    }
}

/// Sends a message whose words were sealed for each device.
pub async fn send_sealed(
    http: &HttpClient,
    session: &AuthorizedSession,
    person: &str,
    client_id: u64,
    registration: u32,
    parcel: &Parcel,
    sealed: &[ForDevice],
) -> SendOutcome {
    if sealed.is_empty() {
        return SendOutcome::Rejected(ErrorCode::Rejected);
    }
    let list = sealed.iter().map(|one| {
        let about = json!({
            "version": 0, "compat_version": 0, "sender_iid": registration, "iid": one.registration,
        });
        let mut inside = parcel.open.clone();
        for (word, sealed) in parcel.words.iter().zip(&one.texts) {
            if !sealed.is_empty() {
                inside[word.name] = json!(match &word.address {
                    Some(address) => put_together(address, sealed),
                    None => sealed.clone(),
                });
            }
        }
        let mut item = json!({
            "toId": one.person, "platform": one.device, "clientId": client_id,
            "imei": session.identity.device_id, "e2eeExt": about.to_string(),
        });
        match parcel.passed_on {
            Some(kind) => add(
                &mut item,
                json!({"msgType": kind, "msgInfo": inside.to_string()}),
            ),
            None => add(&mut item, inside),
        }
        item
    });
    let mut body = json!({
        "listParams": Value::from_iter(list).to_string(), "destType": 3, "threadId": person, "clientId": client_id,
    });
    if let Some(kind) = parcel.passed_on {
        body["msgType"] = json!(kind);
    }
    let path = match parcel.kind {
        "sms" => "/api/e2ee/pc/message/sms",
        "quote" => "/api/e2ee/pc/message/quote",
        "link" => "/api/e2ee/pc/message/link",
        "gif" => "/api/e2ee/pc/message/gif",
        "sticker" => "/api/e2ee/pc/message/sticker",
        "photo" => "/api/e2ee/pc/message/photo",
        "file" => "/api/e2ee/pc/message/file",
        _ => "/api/e2ee/pc/message/forward",
    };
    let sent = http.call(session, Service::Sealed, Method::Post, path, Some(&body));
    SendOutcome::of(sent.await)
}

#[cfg(test)]
mod tests {
    use super::*;
    use im_crypto::KeyPair;
    use im_crypto::signal::{PreKeys, Session, sign_pre_key};

    struct Ours(PreKey, PreKey);

    impl PreKeys for Ours {
        fn signed(&self, id: u32) -> Option<KeyPair> {
            (id == self.0.id).then(|| self.0.keys.again())
        }

        fn once(&self, id: u32) -> Option<KeyPair> {
            (id == self.1.id).then(|| self.1.keys.again())
        }
    }

    #[test]
    fn keys_that_lie_at_the_service_begin_a_session() {
        let identity = |registration| Identity {
            keys: KeyPair::random().unwrap(),
            registration,
        };
        let key = |id| PreKey {
            id,
            keys: KeyPair::random().unwrap(),
        };
        let (anh, ba, ours) = (identity(5), identity(9), Ours(key(10), key(11)));
        let signature = sign_pre_key(&ba, &ours.0).unwrap();
        let once = [PreKey {
            id: 11,
            keys: ours.1.keys.again(),
        }];
        let given = new_keys(&ba, &ours.0, &signature, &once);
        let broken = json!({"deviceId": 0, "preKey": {"iKey": {"id": 1, "key": "x"}}});
        let answer = json!({"data": {"2": [broken, given["key"]]}});
        let bundles = read_bundles(&answer, "2");
        assert_eq!(bundles.len(), 1);
        let (device, bundle) = &bundles[0];
        assert_eq!((*device, bundle.registration), (COMPUTER, 9));
        assert_eq!(bundle.once.unwrap().0, 11);

        let mut session = Session::begin(&anh, bundle).unwrap();
        let hello = our_devices(&[PHONE]);
        let sealed = session.seal(&anh, hello.as_bytes()).unwrap();
        let begun = begin("2", &[(COMPUTER, wrap(&sealed))]);
        let text = begun["data"][0]["data"].as_str().unwrap();
        let back = unwrap(text).unwrap();
        assert_eq!(back, sealed);
        let (_, opened) = Session::answer(None, &ba, &ours, &back.bytes).unwrap();
        assert_eq!(&**opened.plain, br#"{"subDevice":[0]}"#);
        assert!(looks_sealed(text), "the first of a session");
        // As phones write one that is not the first.
        let phone = [&[2, 0x33, 0x0A, 0x21, 5][..], &[7; 60]].concat();
        assert!(looks_sealed(&BASE64.encode(phone)));
        for ordinary in [
            "",
            "AjMK",
            "xin chào",
            "Q2jDoG8gYuG6oW4gbmjDqQ==",
            "AjMzMzMzMzMzMzMzMzMzMzMz",
        ] {
            assert!(!looks_sealed(ordinary), "{ordinary}");
        }
        assert_eq!(unwrap("AAAA"), None);
        assert_eq!(unwrap("?"), None);
    }

    #[test]
    fn an_event_names_who_has_begun_it() {
        let data = json!({"eesession": [
            {"msgId": "77", "uidFrom": "2", "deviceId": 0, "ts": "1700", "data": "Aw=="}, {"deviceId": 1},
        ]});
        let begun = read_begun(&data);
        assert_eq!(begun.len(), 1);
        assert_eq!((&*begun[0].person, begun[0].ts), ("2", 1700));
        let yes = acknowledge(&begun[0], Some("x"), 5);
        assert_eq!(
            (&yes["type"], &yes["data"][0]["data"]),
            (&json!(1), &json!("x"))
        );
        let no = acknowledge(&begun[0], None, 5);
        assert_eq!((&no["type"], &no["data"][0]["iid"]), (&json!(0), &json!(5)));
        assert_eq!(processed(BEGIN, &begun[0])["info"][0]["gid"], "77");
    }

    #[test]
    fn a_sealed_message_becomes_an_ordinary_one() {
        let raw = json!({
            "msgType": "webchat", "uidFrom": "2", "idTo": "1", "content": "AzM=", "isE2EE": 1,
            "paramsExt": {"platformType": 0}, "quote": {"msg": "sealed", "globalMsgId": 1},
        });
        let sealed = read_sealed(&raw.to_string()).unwrap();
        assert_eq!((sealed.from.as_deref(), sealed.device), (Some("2"), PHONE));
        assert_eq!(sealed.texts, ["AzM=", "sealed"]);
        let words = |words: &[&str]| {
            words
                .iter()
                .map(|word| Some(word.as_bytes().to_vec()))
                .collect::<Vec<_>>()
        };
        let content = sealed.clone().with(&words(&["chào", "hỏi"])).unwrap();
        assert_eq!((content.kind, &*content.body), (MessageKind::Text, "chào"));
        assert_eq!(content.quote.unwrap().text, "hỏi");
        // The text counts, whatever becomes of the rest.
        let content = sealed.clone().with(&[Some("chào".into()), None]).unwrap();
        assert!(content.quote.is_none() && content.body == "chào");
        assert!(sealed.with(&[None, Some("hỏi".into())]).is_none());

        let looks = json!({"styles": [{"start": 0, "len": 4, "st": "b"}], "ver": 0}).to_string();
        let raw = json!({
            "msgType": "webchat", "uidFrom": "2", "idTo": "1", "isE2EE": 1, "paramsExt": {"platformType": 2},
            "content": {"action": "rtf", "title": "AzM=", "params": "sealed"},
        });
        let sealed = read_sealed(&raw.to_string()).unwrap();
        let content = sealed.with(&words(&["chào", &looks])).unwrap();
        assert_eq!((&*content.body, content.styles.len()), ("chào", 1));
        let strange = json!({"msgType": "chat.todo", "content": {"href": "x"}});
        assert_eq!(read_sealed(&strange.to_string()), None);
    }

    /// Opens what was sealed by putting a sign before it.
    fn opened(raw: &Value) -> Option<Content> {
        let sealed = read_sealed(&raw.to_string())?;
        let open = |text: &String| Some(text.strip_prefix('A')?.replace('_', " ").into_bytes());
        let plain: Vec<_> = sealed.texts.iter().map(open).collect();
        sealed.with(&plain)
    }

    #[test]
    fn sealed_pictures_and_files_carry_the_key_of_their_content() {
        let entry = |kind: &str, content: Value| {
            json!({"msgType": kind, "uidFrom": "2", "idTo": "1", "isE2EE": 1, "paramsExt": {"platformType": 0},
                "content": content})
        };
        let params = r#"A{"width":4,"height":3,"hd":"https://f.zdn.vn/h.jpg?e2esession=HH"}"#;
        let photo = entry(
            "chat.photo",
            json!({
                "href": "https://f.zdn.vn/a.jpg?e2esession=AK1", "thumb": "https://f.zdn.vn/t.jpg?e2esession=AK2",
                "title": "AĐà_Lạt", "params": params, "description": "",
            }),
        );
        let content = opened(&photo).unwrap();
        let file = content.attachment.unwrap();
        assert_eq!(
            (content.kind, &*content.body),
            (MessageKind::Photo, "Đà Lạt")
        );
        assert_eq!(file.url, "https://f.zdn.vn/h.jpg?e2esession=HH");
        assert_eq!(
            (file.thumb.as_str(), file.width),
            ("https://f.zdn.vn/a.jpg?e2esession=K1", 4)
        );

        let file = entry(
            "share.file",
            json!({
                "href": "https://f.zdn.vn/f?e2esession=AK%2B", "thumb": "", "title": "Ahợp_đồng.pdf",
                "params": r#"A{"fileSize":"9","fileExt":"pdf"}"#,
            }),
        );
        // What was written for an address is read as it was.
        let content = opened(&file).unwrap();
        let file = content.attachment.unwrap();
        assert_eq!((&*file.name, file.size), ("hợp đồng.pdf", 9));
        assert_eq!(file.url, "https://f.zdn.vn/f?e2esession=K+");

        let link = entry(
            "chat.recommended",
            json!({
                "action": "recommened.link", "href": "Ahttps://a.vn/", "title": "Axem", "params": r#"A{"mediaTitle":"Trang"}"#,
            }),
        );
        let content = opened(&link).unwrap();
        assert_eq!(
            (content.kind, &*content.attachment.unwrap().url),
            (MessageKind::Link, "https://a.vn/")
        );
        let person = entry(
            "chat.recommended",
            json!({"title": "AÁnh", "href": "Ahttps://qr.zalo.me/x", "description": "A{}"}),
        );
        assert_eq!(opened(&person).unwrap().kind, MessageKind::Contact);

        let newer = |version: u32| {
            let mut entry = entry("webchat", json!("Achào"));
            entry["e2eeExt"] = json!(json!({"compat_version": version}).to_string());
            opened(&entry).map(|content| content.body)
        };
        assert_eq!(newer(0).as_deref(), Some("chào"));
        assert_eq!(newer(1), None);
    }

    #[test]
    fn numbers_of_a_sticker_are_sealed_as_bytes() {
        let raw = json!({"msgType": "chat.sticker", "uidFrom": "2", "idTo": "1", "isE2EE": 1,
            "content": {"id": "AA", "catId": "AB", "type": "AC"}});
        let sealed = read_sealed(&raw.to_string()).unwrap();
        let bytes = |number: u32| Some(number.to_le_bytes().to_vec());
        let content = sealed.with(&[bytes(70_000), bytes(10), bytes(7)]).unwrap();
        let sticker = content.attachment.unwrap().sticker.unwrap();
        assert_eq!(
            (sticker.id, sticker.category, sticker.style),
            (70_000, 10, 7)
        );
    }

    #[test]
    fn what_lies_open_at_the_service_is_not_sent_as_sealed() {
        let photo = Content {
            kind: MessageKind::Photo,
            ..Content::default()
        };
        let file = Attachment::default();
        let served = |url: &str| Upload {
            url: url.into(),
            best: url.into(),
            thumb: url.into(),
            ..Upload::default()
        };
        let pack = |url: &str| Parcel::pack_file(&photo, &file, Some(&served(url)));
        assert!(pack("https://f.zdn.vn/a.jpg").is_none());
        let parcel = pack("https://f.zdn.vn/a.jpg?e2esession=KEY").unwrap();
        assert_eq!(parcel.words().filter(|word| *word == b"KEY").count(), 4);
        assert!(!parcel.open.to_string().contains("KEY"));
    }

    #[test]
    fn recordings_and_cards_are_read() {
        let entry = |kind: &str, content: Value| json!({"msgType": kind, "uidFrom": "2", "idTo": "1", "isE2EE": 1, "content": content});
        let voice = entry(
            "chat.voice",
            json!({"href": "https://f.zdn.vn/v?e2esession=AK", "params": r#"A{"m4a":"https://f.zdn.vn/v?e2esession=K","duration":900}"#}),
        );
        let voice = opened(&voice).unwrap();
        let file = voice.attachment.unwrap();
        assert_eq!(
            (voice.kind, &*file.url),
            (MessageKind::Voice, "https://f.zdn.vn/v?e2esession=K")
        );
        assert_eq!(file.duration_ms, 900);
        let card = entry(
            "chat.recommended",
            json!({"action": "recommened.user", "title": "AÁnh", "href": "Ahttps://qr.zalo.me/x",
                "description": r#"A{"gUid":"ab12"}"#}),
        );
        let url = opened(&card).unwrap().attachment.unwrap().url;
        assert_eq!(url, "https://qr.zalo.me/x#uid=global:ab12");
    }
}
