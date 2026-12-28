//! What is said to the service about end-to-end encrypted conversations, and the form of their messages. The keys and
//! sessions themselves are in `im_crypto::signal`. See docs/plans/2026-12-28-m8-the-last-four.md.
//!
//! A message is sealed once for every device: those of the other person, and our own others.

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use im_crypto::signal::{Bundle, Identity, Kind, PreKey, Sealed};
use im_model::{Content, ErrorCode, MessageKind, MessageRow, Quote};
use im_transport::{AuthorizedSession, HttpClient, Method, Service};
use serde_json::{Value, json};

use crate::SendOutcome;
use crate::content::{kind_number, parse_stored, unfold};
use crate::parse::{id, number};
use crate::phone_backup::global_ids;
use crate::send::{looks, small_picture};

/// How the service numbers the devices of a person.
pub const PHONE: u32 = 0;
pub const COMPUTER: u32 = 2;

pub const SUBMIT_KEYS: u16 = 540;
pub const ASK_KEYS: u16 = 541;
pub const MORE_KEYS: u16 = 542;
pub const BEGIN: u16 = 543;
pub const ACKNOWLEDGE: u16 = 544;
pub const PROCESSED: u16 = 545;

/// Which version of texts we write.
const TEXT_VERSION: u32 = 1;

/// Words that were sealed for one device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForDevice {
    pub person: String,
    pub device: u32,
    /// Of that device, when the session began.
    pub registration: u32,
    /// Each sealed by itself, in the order of the [`words`]. An empty one stays empty.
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

/// What a sealed message says about itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SealedEntry {
    /// `None` for ourselves.
    pub from: Option<String>,
    pub device: u32,
    /// Each of them sealed by itself.
    pub texts: Vec<String>,
    /// Where in the entry they stand.
    places: Vec<&'static str>,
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

pub fn unwrap(text: &str) -> Option<Sealed> {
    let whole = BASE64.decode(text).ok()?;
    let (kind, bytes) = whole.split_first()?;
    let kind = match kind {
        1 => Kind::Usual,
        3 => Kind::First,
        _ => return None,
    };
    Some(Sealed {
        kind,
        bytes: bytes.to_vec(),
    })
}

/// Reads the original of a message that is sealed. `None` if it is of a kind that we cannot open.
pub fn read_sealed(raw: &str) -> Option<SealedEntry> {
    let mut entry: Value = serde_json::from_str(raw).ok()?;
    if entry["msgType"] != "webchat" {
        return None;
    }
    entry["quote"] = unfold(&entry["quote"]);
    // The text comes first. It is inside if parts of it look different.
    let places = [
        "/content",
        "/content/title",
        "/content/params",
        "/quote/msg",
        "/quote/fromD",
        "/quote/attach",
    ];
    let sealed = |place: &&'static str| {
        let text = entry.pointer(place)?.as_str()?;
        (!text.is_empty()).then(|| (*place, text.to_owned()))
    };
    let (places, texts): (Vec<_>, Vec<_>) = places.iter().filter_map(sealed).unzip();
    if !places.first()?.starts_with("/content") {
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
    /// The message as if it had come in the open. What could not be opened is `None` in `plain`; only the text is
    /// needed.
    pub fn with(mut self, plain: &[Option<String>]) -> Option<Content> {
        plain.first()?.as_ref()?;
        for (place, plain) in self.places.iter().zip(plain) {
            *self.entry.pointer_mut(place)? = json!(plain);
        }
        if self.entry["quote"]["msg"].is_null() {
            self.entry["quote"] = Value::Null;
        }
        self.entry["isE2EE"] = json!(0);
        // What else was sealed is not opened yet.
        for beside in ["mentions", "reference"] {
            self.entry[beside] = Value::Null;
        }
        parse_stored(&self.entry.to_string())
    }
}

/// What has to be sealed of a text: its letters, how they look, and of the message it answers the letters, the
/// name and the global id of who wrote it, and its small picture. Nothing is left out, so that each has its place.
pub async fn words(
    http: &HttpClient,
    session: &AuthorizedSession,
    content: &Content,
    quoted: Option<&MessageRow>,
) -> Result<Vec<String>, ErrorCode> {
    let mut words = vec![content.body.clone(), looks(content).unwrap_or_default()];
    if let Some(quote) = &content.quote {
        let who = std::slice::from_ref(&quote.sender_id);
        let who = global_ids(http, session, who).await?.remove(0);
        let picture = small_picture(quote, quoted).filter(|_| quote.kind != MessageKind::Text);
        words.extend([
            quote.text.clone(),
            quote.sender_name.clone(),
            who,
            picture.unwrap_or_default(),
        ]);
    }
    Ok(words)
}

/// Sends a text whose [`words`] were sealed for each device.
#[allow(clippy::too_many_arguments)] // Bundling them would only move the list elsewhere.
pub async fn send_sealed(
    http: &HttpClient,
    session: &AuthorizedSession,
    person: &str,
    client_id: u64,
    registration: u32,
    texts: &[ForDevice],
    quote: Option<&Quote>,
    quoted: Option<&MessageRow>,
) -> SendOutcome {
    if texts.is_empty() {
        return SendOutcome::Rejected(ErrorCode::Rejected);
    }
    let list = texts.iter().map(|one| {
        let about = json!({
            "version": TEXT_VERSION, "sender_iid": registration, "iid": one.registration,
        });
        let word = |place: usize| one.texts.get(place).filter(|word| !word.is_empty());
        let mut item = json!({
            "toId": one.person, "platform": one.device, "message": word(0), "clientId": client_id,
            "imei": session.identity.device_id, "e2eeExt": about.to_string(),
        });
        let mut put = |name: &str, place| {
            if let Some(word) = word(place) {
                item[name] = json!(word);
            }
        };
        put("textProperties", 1);
        put("qmsg", 2);
        put("qmsgOwnerDName", 3);
        put("qmsgOwner", 4);
        put("qmsgAttach", 5);
        if let Some(quote) = quote {
            let known = Some(quote.server_id.as_str()).filter(|id| !id.is_empty());
            item["qmsgId"] = json!(known.unwrap_or("1"));
            item["qmsgCliId"] = json!(quote.client_id);
            item["qmsgType"] = json!(kind_number(quote.kind));
            item["qmsgTs"] = json!(quoted.map_or(0, |row| row.ts_ms));
        }
        item
    });
    let body = json!({
        "listParams": Value::from_iter(list).to_string(), "destType": 3, "threadId": person, "clientId": client_id,
    });
    let path = match quote {
        None => "/api/e2ee/pc/message/sms",
        Some(_) => "/api/e2ee/pc/message/quote",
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
                .map(|word| Some((*word).to_owned()))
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
        let photo = json!({"msgType": "chat.photo", "content": {"href": "x"}});
        assert_eq!(read_sealed(&photo.to_string()), None);
    }
}
