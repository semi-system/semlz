//! Plays the phone that hands over its messages. See docs/protocol/transfer.md.

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use im_crypto::archive::phone as archive;
use im_crypto::transfer::phone::{begin, bytes, number, piece, write};
use im_store::{PhoneRow, testing::phone_database};
use ruzstd::encoding::{CompressionLevel, compress_to_vec};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhoneSays {
    Yes,
    No,
    Busy,
    /// Shows the question, and nobody answers it.
    Asking,
    /// Says yes, and sends something that cannot be opened.
    Damaged,
    /// It has Android: it only understands the other way, and says yes there.
    Android,
    /// The same, and nobody wants to.
    AndroidNo,
    /// Says nothing until it is woken, while the service still offers a file that is long gone.
    Asleep,
}

pub(crate) struct Phone {
    says: PhoneSays,
    /// Conversation, sender, time and text.
    written: Vec<(String, String, i64, String)>,
    /// What it was asked while it slept.
    missed: Option<Value>,
}

#[derive(Default)]
pub(crate) struct Answer {
    pub(crate) controls: Vec<(&'static str, Value)>,
    pub(crate) files: Vec<(String, Vec<u8>)>,
}

/// Phones with Android have numbers for everyone, which are not the ids.
fn numbered(id: &str) -> i64 {
    id.parse::<i64>().unwrap() * 3
}

/// Turns them back: `/api/znoise`.
pub(crate) fn unnumber(request: &Value) -> Value {
    let of = |name: &str| -> Value {
        let numbers = request[name].as_array().unwrap().iter();
        numbers
            .map(|number| (number.as_i64().unwrap() / 3).to_string())
            .collect()
    };
    json!({"fids": of("fids"), "gids": of("gids")})
}

/// The phone calls everyone by other names.
fn noise(id: &str) -> Vec<u8> {
    format!("noise-{id}").into_bytes()
}

fn partition(id: &str) -> Vec<u8> {
    let kind = if id.starts_with('9') {
        "group"
    } else {
        "oneone"
    };
    format!("{kind}/noise-{id}").into_bytes()
}

impl Phone {
    pub(crate) fn new(says: PhoneSays, written: &[(&str, &str, i64, &str)]) -> Self {
        let written = written.iter().map(|(conversation, sender, ts, text)| {
            (
                (*conversation).to_owned(),
                (*sender).to_owned(),
                *ts,
                (*text).to_owned(),
            )
        });
        Self {
            says,
            written: written.collect(),
            missed: None,
        }
    }

    /// Somebody wakes it.
    pub(crate) fn wake(&mut self) -> Answer {
        let missed = self.missed.take();
        let Some(request) = missed.filter(|_| self.says == PhoneSays::Asleep) else {
            return Answer::default();
        };
        self.says = PhoneSays::Yes;
        self.answer(&request)
    }

    pub(crate) fn answer(&mut self, request: &Value) -> Answer {
        let sync = &request["syncId"];
        let status = |status: i64| ("transfer_status", json!({"syncId": sync, "status": status}));
        let mut answer = Answer {
            controls: vec![status(3)],
            files: vec![],
        };
        match self.says {
            PhoneSays::Android | PhoneSays::AndroidNo => return Answer::default(),
            PhoneSays::Asleep => {
                self.missed = Some(request.clone());
                return Answer::default();
            }
            PhoneSays::Asking => return answer,
            PhoneSays::No => answer.controls.push(status(6)),
            PhoneSays::Busy => answer.controls.push(status(8)),
            PhoneSays::Yes | PhoneSays::Damaged => {
                answer.controls.push(status(4));
                self.hand_over(request, &mut answer);
            }
        }
        answer
    }

    /// `request` is what comes to `/api/message/pull_mobile_msg`.
    pub(crate) fn pack(&self, request: &Value) -> Answer {
        let confirm = |action: i64| {
            (
                "user_confirm",
                json!({"user_action": action, "pc_name": request["pc_name"]}),
            )
        };
        let mut answer = Answer::default();
        match self.says {
            PhoneSays::Android => {}
            PhoneSays::AndroidNo => {
                answer.controls.push(confirm(0));
                return answer;
            }
            PhoneSays::Asleep => {
                let about = json!({"url": "$files/long-gone", "file_name": "backup.db.crypt", "encrypted_key": ""});
                answer.controls.push(("syncmsg_info", about));
                return answer;
            }
            _ => return answer,
        }
        answer.controls.push(confirm(1));
        answer
            .controls
            .push(("transfer_error", json!({"status": 1, "error_code": 0})));
        let mut files: Vec<(String, Vec<PhoneRow>)> = Vec::new();
        for (place, (conversation, sender, ts, text)) in self.written.iter().enumerate() {
            let number = numbered(conversation);
            let name = if conversation.starts_with('9') {
                format!("group_{number}.db")
            } else {
                format!("{number}.db")
            };
            let row = PhoneRow {
                sender: numbered(sender),
                client_id: 70 + place as i64,
                server_id: 80 + place as i64,
                ts_ms: *ts,
                text: text.clone(),
                ..PhoneRow::default()
            };
            match files.iter_mut().find(|(known, _)| *known == name) {
                Some((_, rows)) => rows.push(row),
                None => files.push((name, vec![row])),
            }
        }
        let mut files: Vec<_> = files
            .into_iter()
            .map(|(name, rows)| (name, phone_database(&rows)))
            .collect();
        // Neither of these spoils the others.
        files.insert(1, ("77.db".into(), vec![7; 5000]));
        files.insert(0, (String::new(), b"index".to_vec()));
        let (key, file) = archive::seal(request["public_key"].as_str().unwrap(), &files);
        let about = json!({
            "url": "$files/archive", "file_name": "backup.db.crypt", "encrypted_key": key,
            "checksum_code": archive::checksum(&file),
        });
        answer.controls.push(("syncmsg_info", about));
        answer.files.push(("archive".into(), file));
        answer
    }

    fn hand_over(&self, request: &Value, answer: &mut Answer) {
        let key = |name: &str| BASE64.decode(request[name].as_str().unwrap()).unwrap();
        let (first, session) = begin(&key("ik"), &key("ek"), b"");
        let chunk = if request["req"]["type"] == "conversation" {
            self.conversations()
        } else {
            self.messages(&request["req"]["queries"])
        };
        let packed = compress_to_vec(&*chunk, CompressionLevel::Fastest);
        let mut sealed = write(&session, &packed);
        if self.says == PhoneSays::Damaged {
            sealed[40] ^= 1;
        }
        let sync = request["syncId"].as_str().unwrap();
        // The keys come last, and still have to be used first.
        for (place, kind, file) in [(0, 1, piece(&sealed)), (1, 2, piece(&first))] {
            let name = format!("{sync}-{place}");
            let batch = json!({
                "syncId": sync, "idx": place, "isLast": place == 1, "err": 0, "msgUrl": format!("$files/{name}"),
                "batchType": kind, "scopes": [],
            });
            answer.controls.push(("upload_batch", batch));
            answer.files.push((name, file));
        }
    }

    fn conversations(&self) -> Vec<u8> {
        let mut whole = number(1, 1);
        let mut known = Vec::new();
        for (conversation, ..) in &self.written {
            if known.contains(&conversation) {
                continue;
            }
            known.push(conversation);
            let mine = self.written.iter().filter(|(of, ..)| of == conversation);
            let last = mine.map(|(_, _, ts, _)| *ts).max().unwrap_or(0);
            let record = [
                bytes(1, &noise(conversation)),
                number(2, if conversation.starts_with('9') { 2 } else { 1 }),
                number(4, last.unsigned_abs()),
            ];
            whole.extend(bytes(2, &record.concat()));
        }
        whole
    }

    fn messages(&self, queries: &Value) -> Vec<u8> {
        let mut whole = number(1, 1);
        for query in queries.as_array().unwrap() {
            let name = query["partition"].as_str().unwrap().as_bytes();
            let mut record = bytes(1, name);
            for (place, (conversation, sender, ts, text)) in self.written.iter().enumerate() {
                if partition(conversation) != name {
                    continue;
                }
                let message = [
                    bytes(1, &noise(sender)),
                    number(2, 70 + place as u64),
                    number(3, 5),
                    // Text is 0, and what is 0 is left out.
                    number(5, ts.unsigned_abs()),
                    number(6, 80 + place as u64),
                    bytes(7, text.as_bytes()),
                ];
                record.extend(bytes(2, &message.concat()));
            }
            whole.extend(bytes(2, &record));
        }
        whole
    }
}
