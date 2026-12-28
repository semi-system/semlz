//! What is said to the service about end-to-end encrypted conversations, and the form of their messages. The keys and
//! sessions themselves are in `im_crypto::signal`. See docs/plans/2026-12-28-m8-the-last-four.md.
//!
//! A message is sealed once for every device: those of the other person, and our own others.

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use im_crypto::signal::{Bundle, Identity, Kind, PreKey, Sealed};
use im_model::{Content, ErrorCode};
use im_transport::{AuthorizedSession, HttpClient, Method, Service};
use serde_json::{Value, json};

use crate::SendOutcome;
use crate::content::parse_stored;
use crate::parse::{id, number};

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
    pub text: String,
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
    pub text: String,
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
    let entry: Value = serde_json::from_str(raw).ok()?;
    let is_text = entry["msgType"] == "webchat";
    let text = entry["content"].as_str().filter(|_| is_text)?.to_owned();
    let from = id(&entry["uidFrom"]);
    let device = number(&entry["paramsExt"]["platformType"]);
    Some(SealedEntry {
        from,
        device: device.map_or(Some(PHONE), |device| u32::try_from(device).ok())?,
        text,
        entry,
    })
}

impl SealedEntry {
    /// The message as if it had come in the open.
    pub fn with(mut self, plain: &str) -> Option<Content> {
        self.entry["content"] = json!(plain);
        self.entry["isE2EE"] = json!(0);
        // What else was sealed is not opened yet.
        for beside in ["quote", "mentions", "reference"] {
            self.entry[beside] = Value::Null;
        }
        parse_stored(&self.entry.to_string())
    }
}

/// Sends a text that was sealed for each device.
pub async fn send_sealed(
    http: &HttpClient,
    session: &AuthorizedSession,
    person: &str,
    client_id: u64,
    registration: u32,
    texts: &[ForDevice],
) -> SendOutcome {
    if texts.is_empty() {
        return SendOutcome::Rejected(ErrorCode::Rejected);
    }
    let list = texts.iter().map(|one| {
        let about = json!({
            "version": TEXT_VERSION, "sender_iid": registration, "iid": one.registration,
        });
        json!({
            "toId": one.person, "platform": one.device, "message": one.text, "clientId": client_id,
            "imei": session.identity.device_id, "e2eeExt": about.to_string(),
        })
    });
    let body = json!({
        "listParams": Value::from_iter(list).to_string(), "destType": 3, "threadId": person, "clientId": client_id,
    });
    let path = "/api/e2ee/pc/message/sms";
    let sent = http.call(session, Service::Sealed, Method::Post, path, Some(&body));
    SendOutcome::of(sent.await)
}

#[cfg(test)]
mod tests {
    use im_crypto::KeyPair;
    use im_crypto::signal::{PreKeys, Session, sign_pre_key};
    use im_model::MessageKind;

    use super::*;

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
        assert_eq!(sealed.text, "AzM=");
        let content = sealed.with("chào").unwrap();
        assert_eq!((content.kind, &*content.body), (MessageKind::Text, "chào"));
        assert!(content.quote.is_none());
        let photo = json!({"msgType": "chat.photo", "content": {"href": "x"}});
        assert_eq!(read_sealed(&photo.to_string()), None);
    }
}
