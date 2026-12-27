//! Phones with Android hand over everything at once, in one file. See "Phones with Android" in
//! docs/protocol/transfer.md.

use std::collections::HashMap;
use std::ops::ControlFlow;
use std::sync::OnceLock;

use im_crypto::archive::{Archive, ArchiveKey};
use im_model::ErrorCode;
use im_store::{IncomingMessage, PhoneRow, read_phone_database};
use im_transport::{AuthorizedSession, HttpClient, Method, Service};
use serde_json::{Value, json};
use tokio::sync::mpsc::{Sender, UnboundedSender, channel};
use tokio::task::spawn_blocking;

use crate::parse::id;
use crate::transfer::{Phone, Place, Told, TransferStep, dress, log_kinds, understand};

/// Numbers that are asked about at a time.
const NUMBERS: usize = 200;
/// Of the messages of one conversation. More than anybody writes.
const LARGEST: usize = 512 << 20;

/// What it takes to ask such a phone.
pub struct Archives {
    key: Option<String>,
    /// The public key, once the phone was asked for an archive.
    asked: OnceLock<String>,
}

impl Archives {
    /// `key` is what [`Phone::new_key`] got the last time. The phone should always see the same one.
    pub fn new(key: Option<String>) -> Self {
        Self {
            key,
            asked: OnceLock::new(),
        }
    }
}

/// The service keeps the archive until it is told that nobody needs it any more, and the phone goes on showing that it
/// is busy. To be called in the end, however that was.
pub async fn end_archive(
    http: &HttpClient,
    session: &AuthorizedSession,
    archives: &Archives,
    name: &str,
    given_up: bool,
) {
    let Some(key) = archives.asked.get() else {
        return;
    };
    let device = &session.identity.device_id;
    let (path, body) = if given_up {
        let body = json!({"pc_name": name, "public_key": key, "imei": device});
        ("/api/message/cancel_pull_mobile_msg", body)
    } else {
        let body = json!({"public_key": key, "imei": device});
        ("/api/message/delete_snapshot_mobile_msg", body)
    };
    let ended = http.call(session, Service::File, Method::Get, path, Some(&body));
    if let Err(error) = ended.await {
        log::info!("the archive of the phone may still be there: {error}");
    }
}

/// One conversation, still in the numbers of the phone.
struct Part {
    place: Place,
    number: i64,
    rows: Vec<PhoneRow>,
}

impl Phone<'_> {
    /// Asks for an archive. The phone shows a question then.
    pub(crate) async fn ask_for_archive(&self, name: &str) -> Result<ArchiveKey, ErrorCode> {
        let kept = self.archives.key.clone();
        let key = spawn_blocking(move || {
            let kept = kept.and_then(|text| ArchiveKey::from_text(&text).ok());
            let key = kept.map_or_else(ArchiveKey::random, Ok)?;
            let (text, public) = (key.to_text()?, key.public()?);
            Ok::<_, im_crypto::CryptoError>((key, text, public))
        });
        let key = key.await.map_err(|_| ErrorCode::Internal)?;
        let (key, text, public) = key.map_err(|_| ErrorCode::Internal)?;
        let _ = self.new_key.send(text.to_string());
        let body = json!({
            "pc_name": name, "public_key": public, "from_seq_id": 0, "is_retry": 0, "min_seq_id": 0,
            "temp_key": "", "imei": self.session.identity.device_id,
        });
        let path = "/api/message/pull_mobile_msg";
        let asked = self
            .http
            .call(self.session, Service::File, Method::Get, path, Some(&body));
        asked.await?;
        let _ = self.archives.asked.set(public);
        Ok(key)
    }

    /// `about` is what the phone says about its archive.
    pub(crate) async fn take_archive(
        &self,
        about: &Value,
        key: ArchiveKey,
        from_ms: i64,
        tell: &mut impl FnMut(TransferStep),
        keep: &UnboundedSender<Vec<IncomingMessage>>,
    ) -> Result<(), ErrorCode> {
        let text = |name: &str| about[name].as_str().unwrap_or_default().to_owned();
        let file = self.fetch(&text("url")).await?;
        log::info!("the archive of the phone has {} bytes", file.len());
        let sum = Some(text("checksum_code")).filter(|sum| !sum.is_empty());
        let sum = sum.unwrap_or_else(|| text("checksum"));
        let secret = text("encrypted_key");
        let opened = spawn_blocking(move || key.open(&secret, &sum, file));
        let opened = opened.await.map_err(|_| ErrorCode::Internal)?;
        let archive = opened.map_err(|_| {
            log::warn!("the archive of the phone cannot be opened");
            ErrorCode::Internal
        })?;
        let all = u32::try_from(archive.len()).unwrap_or(u32::MAX);
        let (mut done, mut messages) = (0, 0);
        let mut step = |done, messages| {
            tell(TransferStep::Receiving {
                done,
                all,
                messages,
            });
        };
        step(done, messages);
        // Two at most wait, so that not all of it is in memory.
        let (hand, mut parts) = channel(2);
        let reading = spawn_blocking(move || read_parts(&archive, from_ms, &hand));
        let mut known = HashMap::new();
        while let Some(part) = parts.recv().await {
            done += 1;
            if let Some(part) = part {
                self.learn_numbers(&mut known, &part).await?;
                let told: Vec<_> = part.rows.iter().map(|row| told_by(&part, row)).collect();
                log_kinds(&told);
                let read = understand(&told, &known, &self.session.remote_uid);
                messages += u32::try_from(read.len()).unwrap_or(0);
                keep.send(read).map_err(|_| ErrorCode::Internal)?;
            }
            step(done, messages);
        }
        reading.await.map_err(|_| ErrorCode::Internal)??;
        log::info!("{messages} messages from the archive");
        Ok(())
    }

    /// Finds out who is meant by the numbers.
    async fn learn_numbers(
        &self,
        known: &mut HashMap<String, String>,
        part: &Part,
    ) -> Result<(), ErrorCode> {
        let mut people: Vec<_> = part.rows.iter().map(|row| row.sender).collect();
        let mut groups = Vec::new();
        match part.place {
            Place::Person => people = vec![part.number],
            Place::Group => groups.push(part.number),
        }
        people.retain(|number| *number > 0 && !known.contains_key(&person(*number)));
        people.sort_unstable();
        people.dedup();
        groups.retain(|number| !known.contains_key(&group(*number)));
        for (at, some) in people.chunks(NUMBERS).chain([&[][..]]).enumerate() {
            let groups = if at == 0 { &*groups } else { &[] };
            if some.is_empty() && groups.is_empty() {
                continue;
            }
            let body = json!({"fids": some, "gids": groups});
            let answer = self.http.call(
                self.session,
                Service::Numbers,
                Method::Post,
                "/api/znoise",
                Some(&body),
            );
            let answer = answer.await?;
            // In the same order. Without an answer somebody stays unknown, and is not asked about again.
            for (at, number) in some.iter().enumerate() {
                let found = id(&answer["fids"][at]).unwrap_or_default();
                known.insert(person(*number), found);
            }
            for (at, number) in groups.iter().enumerate() {
                let found = id(&answer["gids"][at]).unwrap_or_default();
                known.insert(group(*number), found);
            }
        }
        // Between two people whoever is not the other one is us.
        known.insert(OURSELVES.into(), self.session.remote_uid.clone());
        Ok(())
    }
}

const OURSELVES: &str = "me";

fn person(number: i64) -> String {
    format!("person {number}")
}

fn group(number: i64) -> String {
    format!("group {number}")
}

/// Hands over one conversation after the other, or nothing for a file that is none.
fn read_parts(
    archive: &Archive,
    from_ms: i64,
    hand: &Sender<Option<Part>>,
) -> Result<(), ErrorCode> {
    let mut unreadable = 0;
    let unpacked = archive.unpack(LARGEST, |name, file| {
        let part = place_of(name).and_then(|(place, number)| {
            let rows = read_phone_database(file, from_ms);
            // One that is damaged does not spoil the others.
            unreadable += u32::from(rows.is_err());
            Some(Part {
                place,
                number,
                rows: rows.ok()?,
            })
        });
        match hand.blocking_send(part) {
            Ok(()) => ControlFlow::Continue(()),
            Err(_) => ControlFlow::Break(()),
        }
    });
    if unreadable > 0 {
        log::warn!("{unreadable} conversations of the phone cannot be read");
    }
    unpacked.map_err(|_| {
        log::warn!("the archive of the phone is damaged");
        ErrorCode::Internal
    })
}

/// `<number>.db` for a person and `group_<number>.db` for a group.
fn place_of(name: &str) -> Option<(Place, i64)> {
    let name = name.rsplit('/').next()?.strip_suffix(".db")?;
    let (place, number) = match name.strip_prefix("group_") {
        Some(number) => (Place::Group, number),
        None => (Place::Person, name),
    };
    let is_number = number.bytes().all(|byte| byte.is_ascii_digit());
    Some((place, number.parse().ok().filter(|_| is_number)?))
}

fn told_by(part: &Part, row: &PhoneRow) -> Told {
    let conversation = match part.place {
        Place::Person => person(part.number),
        Place::Group => group(part.number),
    };
    let sender = match part.place {
        Place::Person if row.sender != part.number => OURSELVES.into(),
        _ => person(row.sender),
    };
    let entry = json!({
        "dName": "", "cliMsgId": row.client_id, "msgId": row.server_id, "ts": row.ts_ms,
    });
    let card = card_in(&row.more);
    let entry = dress(
        entry,
        u64::try_from(row.kind).unwrap_or(u64::MAX),
        json!(row.text),
        card,
    );
    Told {
        place: part.place,
        conversation,
        sender,
        entry,
    }
}

/// The first object of JSON between bytes that nobody knows.
fn card_in(more: &[u8]) -> Option<Value> {
    let begins = more.iter().enumerate().filter(|(_, byte)| **byte == b'{');
    // A few are enough: the card comes early.
    begins.take(16).find_map(|(at, _)| {
        let mut values = serde_json::Deserializer::from_slice(&more[at..]).into_iter::<Value>();
        let value = values.next()?.ok()?;
        value
            .as_object()
            .is_some_and(|card| !card.is_empty())
            .then_some(value)
    })
}

#[cfg(test)]
mod tests {
    use im_model::MessageKind;

    use super::*;

    #[test]
    fn names_of_files_tell_whose_they_are() {
        assert_eq!(place_of("12.db"), Some((Place::Person, 12)));
        assert_eq!(place_of("x/group_9.db"), Some((Place::Group, 9)));
        for other in ["", "a.db", "group_.db", "12", "-1.db", "+1.db", ".db"] {
            assert_eq!(place_of(other), None, "{other}");
        }
    }

    #[test]
    fn rows_become_ordinary_messages() {
        let row = |sender, kind, text: &str, more: &str| PhoneRow {
            sender,
            client_id: 70,
            server_id: 80,
            kind,
            ts_ms: 1_700_000_000_000,
            text: text.into(),
            more: [b"\x00\x07{", more.as_bytes(), b"\xff\x00"].concat(),
        };
        let photo = r#"{"href":"https://p.zdn.vn/a.jpg","thumb":"https://p.zdn.vn/t.jpg","params":"{\"width\":300,\"height\":200}"}"#;
        let known = [("person 7", "2"), (OURSELVES, "1"), ("group 9", "99")];
        let known = known.map(|(a, b)| (a.to_owned(), b.to_owned())).into();
        let read = |part: &Part| {
            let told: Vec<_> = part.rows.iter().map(|row| told_by(part, row)).collect();
            understand(&told, &known, "1")
        };
        let direct = read(&Part {
            place: Place::Person,
            number: 7,
            rows: vec![
                row(7, 0, "chào", ""),
                row(4, 0, "ừ", ""),
                row(7, 3, "Biển", photo),
                row(7, 77, "?", ""),
            ],
        });
        let short: Vec<_> = direct
            .iter()
            .map(|m| (&*m.sender_id, m.outgoing, m.kind, &*m.body))
            .collect();
        assert_eq!(
            short[..3],
            [
                ("2", false, MessageKind::Text, "chào"),
                ("1", true, MessageKind::Text, "ừ"),
                ("2", false, MessageKind::Photo, "Biển"),
            ]
        );
        assert_eq!(direct[3].kind, MessageKind::Unsupported);
        assert_eq!(direct[2].attachment.as_ref().unwrap().width, 300);
        assert!(direct.iter().all(|m| m.conversation.remote_id == "2"));

        let group = read(&Part {
            place: Place::Group,
            number: 9,
            rows: vec![row(7, 0, "cả nhà", ""), row(5, 0, "ai", "")],
        });
        assert_eq!(group.len(), 1, "whoever cannot be named is left out");
        assert_eq!(group[0].conversation.remote_id, "99");
    }
}
