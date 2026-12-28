//! The history of an account in one file, to keep or to take to another computer. It is a database like the
//! one here, so that newer versions can read what older ones have written, but opens with a password.

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use im_model::{Contact, ConversationId, MessageRow};
use rusqlite::{Connection, OptionalExtension, params};

use crate::conversations::{OURSELVES, kind_from};
use crate::{
    DbKey, IncomingMessage, Progress, ReactionEvent, Recalled, Receipt, StoreError, messages,
    schema,
};

/// Tells such a file from other databases: "Seml".
const MARK: i32 = 0x5365_6D6C;
const ACCOUNT: &str = "account";
/// Copied at once, before it is told how far it is.
const PART: usize = 2000;

/// Writes everything the server knows of. What deletes itself is left out: a file would keep it for good.
/// `goes_on` hears how much is done and of how much, and may end it. A file that is there already is only
/// replaced by a whole one.
pub(crate) fn write(
    from: (&Path, &DbKey),
    to: &Path,
    password: &str,
    account: &str,
    goes_on: impl FnMut(u64, u64) -> bool,
) -> Result<u64, StoreError> {
    let mut name = to.file_name().ok_or(StoreError::Io)?.to_owned();
    name.push(".part");
    let part = to.with_file_name(name);
    let _ = fs::remove_file(&part);
    let written = fill(from, &part, password, account, goes_on).and_then(|count| {
        let file = File::options()
            .write(true)
            .open(&part)
            .map_err(StoreError::from)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&part, to)?;
        Ok(count)
    });
    if written.is_err() {
        let _ = fs::remove_file(&part);
    }
    written
}

fn fill(
    (here, key): (&Path, &DbKey),
    part: &Path,
    password: &str,
    account: &str,
    mut goes_on: impl FnMut(u64, u64) -> bool,
) -> Result<u64, StoreError> {
    let mut db = Connection::open(part)?;
    unlock(&db, password)?;
    // Whatever goes wrong, the file is thrown away.
    db.execute_batch(
        "PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF; PRAGMA temp_store = MEMORY;
         PRAGMA foreign_keys = OFF;",
    )?;
    db.execute(
        "ATTACH ?1 AS here KEY ?2",
        params![here.to_str().ok_or(StoreError::Io)?, *key.text()],
    )?;
    let transaction = db.transaction()?;
    schema::bring_up_to_date(&transaction, 0)?;
    transaction.pragma_update(None, "application_id", MARK)?;
    transaction.execute(
        "INSERT INTO main.kept (name, value) VALUES (?1, ?2)",
        [ACCOUNT, account],
    )?;
    transaction.execute(
        "INSERT INTO main.conversations SELECT * FROM here.conversations WHERE remote_id <> ?1",
        [OURSELVES],
    )?;
    let ids: Vec<i64> = {
        let mut query = transaction.prepare(
            "SELECT id FROM here.messages WHERE server_id IS NOT NULL AND expires_ms = 0 ORDER BY id",
        )?;
        let ids = query.query_map([], |row| row.get(0))?;
        ids.collect::<Result<_, _>>()?
    };
    let all = ids.len() as u64;
    let mut done = 0;
    for ids in ids.chunks(PART) {
        if !goes_on(done, all) {
            return Err(StoreError::Stopped);
        }
        for table in ["messages", "attachments", "quotes", "mentions", "styles"] {
            let id = if table == "messages" { "id" } else { "message" };
            let mut copy = transaction.prepare_cached(&format!(
                "INSERT INTO main.{table} SELECT * FROM here.{table} WHERE {id} = ?1"
            ))?;
            for id in ids {
                copy.execute([id])?;
            }
        }
        done += ids.len() as u64;
    }
    transaction.execute_batch(
        "INSERT INTO main.reactions SELECT * FROM here.reactions;
         INSERT INTO main.seen SELECT * FROM here.seen;",
    )?;
    transaction.commit()?;
    db.close().map_err(|(_, error)| error)?;
    goes_on(done, all);
    Ok(done)
}

fn unlock(db: &Connection, password: &str) -> Result<(), StoreError> {
    db.execute_batch("PRAGMA cipher_log_level = NONE")?;
    db.pragma_update(None, "key", password)?;
    db.query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))?;
    Ok(())
}

/// A file made by [`crate::Store::back_up`], being read.
pub struct Backup {
    // Before `copy`, which cannot be removed while it is open.
    db: Connection,
    messages: Vec<i64>,
    read: usize,
    _copy: Scratch,
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

impl Backup {
    /// Works with a copy at `scratch`, because an older file is first brought up to date. Takes a moment.
    /// `WrongKey` can also mean that it is no such file at all.
    pub fn open(
        file: &Path,
        scratch: &Path,
        password: &str,
        account: &str,
    ) -> Result<Self, StoreError> {
        if password.is_empty() {
            return Err(StoreError::WrongKey);
        }
        let copy = Scratch(scratch.to_owned());
        fs::copy(file, scratch)?;
        // The copy inherits it where the original may not be changed, as on a disc.
        #[allow(clippy::permissions_set_readonly_false)] // Only the copy, inside our own folder.
        if let Ok(mut permissions) = fs::metadata(scratch).map(|of| of.permissions())
            && permissions.readonly()
        {
            permissions.set_readonly(false);
            fs::set_permissions(scratch, permissions)?;
        }
        let mut db = Connection::open(scratch)?;
        unlock(&db, password)?;
        let mark: i32 = db.query_row("PRAGMA application_id", [], |row| row.get(0))?;
        if mark != MARK {
            return Err(StoreError::Corrupt);
        }
        let version: u32 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        db.execute_batch(
            "PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF; PRAGMA temp_store = MEMORY;",
        )?;
        let transaction = db.transaction()?;
        schema::bring_up_to_date(&transaction, version)?;
        let of: Option<String> = transaction
            .query_row("SELECT value FROM kept WHERE name = ?1", [ACCOUNT], |row| {
                row.get(0)
            })
            .optional()?;
        if of.as_deref() != Some(account) {
            return Err(StoreError::OtherAccount);
        }
        transaction.commit()?;
        let messages = {
            let mut query = db.prepare("SELECT id FROM messages WHERE server_id IS NOT NULL AND removed = 0 ORDER BY conversation, ts_ms, id")?;
            let ids = query.query_map([], |row| row.get(0))?;
            ids.collect::<Result<_, _>>()?
        };
        Ok(Self {
            db,
            messages,
            read: 0,
            _copy: copy,
        })
    }

    pub fn len(&self) -> usize {
        self.messages.len()
    }

    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }

    /// The next ones as if they came from the server, or none at the end.
    pub fn next(&mut self, limit: usize) -> Result<Vec<IncomingMessage>, StoreError> {
        let end = self.messages.len().min(self.read + limit);
        let mut next = Vec::with_capacity(end - self.read);
        for id in &self.messages[self.read..end] {
            let Some((conversation, row)) = messages::one(&self.db, *id)? else {
                continue;
            };
            let raw = messages::raw(&self.db, *id)?;
            let recalled = row.recalled;
            let Some(message) = again(conversation, row, raw) else {
                continue;
            };
            let recall = recalled.then(|| IncomingMessage {
                recalls: Some(Recalled {
                    server_id: Some(message.server_id.clone()),
                    client_id: None,
                }),
                ..message.clone()
            });
            next.push(message);
            next.extend(recall);
        }
        self.read = end;
        Ok(next)
    }

    /// Everyone with a name, friends or not.
    pub fn people(&self) -> Result<Vec<Contact>, StoreError> {
        let mut query = self.db.prepare(
            "SELECT kind, remote_id, iif(title = '', peer_name, title) name, avatar FROM conversations WHERE name <> ''",
        )?;
        let people = query.query_map([], |row| {
            Ok(Contact {
                id: ConversationId {
                    kind: kind_from(row.get(0)?),
                    remote_id: row.get(1)?,
                },
                name: row.get(2)?,
                avatar: row.get(3)?,
            })
        })?;
        Ok(people.collect::<Result<_, _>>()?)
    }

    pub fn reactions(&self) -> Result<Vec<ReactionEvent>, StoreError> {
        let mut query = self.db.prepare(
            "SELECT c.kind, c.remote_id, r.server_id, r.user_id, r.icon, r.mine, r.ts_ms
             FROM reactions r JOIN conversations c ON c.id = r.conversation",
        )?;
        let events = query.query_map([], |row| {
            Ok(ReactionEvent {
                conversation: ConversationId {
                    kind: kind_from(row.get(0)?),
                    remote_id: row.get(1)?,
                },
                server_id: row.get(2)?,
                user_id: row.get(3)?,
                icon: row.get(4)?,
                mine: row.get(5)?,
                ts_ms: Some(row.get(6)?),
            })
        })?;
        Ok(events.collect::<Result<_, _>>()?)
    }

    /// How far our messages had got.
    pub fn receipts(&self) -> Result<Vec<Receipt>, StoreError> {
        let mut query = self.db.prepare(
            "SELECT kind, remote_id, 0, delivered_ms, '' FROM conversations WHERE delivered_ms > 0
             UNION ALL SELECT kind, remote_id, 1, seen_ms, '' FROM conversations WHERE seen_ms > 0
             UNION ALL SELECT c.kind, c.remote_id, 1, s.until_ms, s.user_id
                 FROM seen s JOIN conversations c ON c.id = s.conversation",
        )?;
        let receipts = query.query_map([], |row| {
            let person: String = row.get(4)?;
            Ok(Receipt {
                conversation: ConversationId {
                    kind: kind_from(row.get(0)?),
                    remote_id: row.get(1)?,
                },
                progress: if row.get(2)? {
                    Progress::Seen
                } else {
                    Progress::Delivered
                },
                people: Some(person)
                    .filter(|id| !id.is_empty())
                    .into_iter()
                    .collect(),
                server_id: None,
                ts_ms: Some(row.get(3)?),
            })
        })?;
        Ok(receipts.collect::<Result<_, _>>()?)
    }
}

fn again(
    conversation: ConversationId,
    row: MessageRow,
    raw: Option<String>,
) -> Option<IncomingMessage> {
    Some(IncomingMessage {
        conversation,
        server_id: row.server_id?,
        client_id: row.client_id,
        sender_id: row.sender_id,
        sender_name: row.sender_name,
        body: row.body,
        kind: row.kind,
        attachment: row.attachment,
        quote: row.quote,
        mentions: row.mentions,
        styles: row.styles,
        ts_ms: row.ts_ms,
        outgoing: row.outgoing,
        raw,
        live: false,
        recalls: None,
        lifetime_ms: 0,
    })
}
