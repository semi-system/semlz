//! Keys and sessions of end-to-end encrypted conversations. What they are is only known to im-crypto; here they are
//! bytes.

use rusqlite::{Connection, OptionalExtension, params};
use zeroize::Zeroizing;

use crate::StoreError;

/// What was opened is kept until the message is surely in its conversation, because it cannot be opened twice.
const MOST_OPENED: i64 = 2000;

/// A key that lies at the server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecretKey {
    pub id: u32,
    /// Good for one session only.
    pub once: bool,
    pub secret: Zeroizing<[u8; 32]>,
}

/// What changes when a message is opened or sealed. All of it, or nothing.
#[derive(Clone, Debug, Default)]
pub struct SecretStep {
    pub person: String,
    pub device: u32,
    pub session: Zeroizing<Vec<u8>>,
    /// The one-time key of ours that must not be used again.
    pub used: Option<u32>,
    /// A name of the sealed message that nobody can guess the content from, and the content.
    pub opened: Option<(Vec<u8>, Zeroizing<Vec<u8>>)>,
}

/// Begins from nothing, or replaces everything of before.
pub(crate) fn begin_anew(db: &Connection, keys: &[SecretKey]) -> Result<(), StoreError> {
    db.execute_batch("DELETE FROM secret_keys; DELETE FROM secret_sessions;")?;
    add_keys(db, keys)
}

pub(crate) fn add_keys(db: &Connection, keys: &[SecretKey]) -> Result<(), StoreError> {
    let mut insert = db.prepare_cached(
        "INSERT OR REPLACE INTO secret_keys (id, once, secret) VALUES (?1, ?2, ?3)",
    )?;
    for key in keys {
        insert.execute(params![key.id, key.once, key.secret.as_slice()])?;
    }
    Ok(())
}

pub(crate) fn keys(db: &Connection) -> Result<Vec<SecretKey>, StoreError> {
    let mut query = db.prepare_cached("SELECT id, once, secret FROM secret_keys ORDER BY id")?;
    let rows = query.query_map([], |row| {
        Ok(SecretKey {
            id: row.get(0)?,
            once: row.get(1)?,
            secret: Zeroizing::new(row.get(2)?),
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(crate) fn session(
    db: &Connection,
    person: &str,
    device: u32,
) -> Result<Option<Zeroizing<Vec<u8>>>, StoreError> {
    let mut query =
        db.prepare_cached("SELECT session FROM secret_sessions WHERE person = ?1 AND device = ?2")?;
    let found = query.query_row(params![person, device], |row| row.get(0));
    Ok(found.optional()?.map(Zeroizing::new))
}

/// The devices of somebody that there is a session with.
pub(crate) fn devices(db: &Connection, person: &str) -> Result<Vec<u32>, StoreError> {
    let mut query =
        db.prepare_cached("SELECT device FROM secret_sessions WHERE person = ?1 ORDER BY device")?;
    let rows = query.query_map([person], |row| row.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Everyone that there is a session with.
pub(crate) fn people(db: &Connection) -> Result<Vec<String>, StoreError> {
    let mut query = db.prepare_cached("SELECT DISTINCT person FROM secret_sessions")?;
    let rows = query.query_map([], |row| row.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(crate) fn step(db: &Connection, step: &SecretStep) -> Result<(), StoreError> {
    db.execute(
        "INSERT INTO secret_sessions (person, device, session) VALUES (?1, ?2, ?3)
         ON CONFLICT DO UPDATE SET session = excluded.session",
        params![step.person, step.device, step.session.as_slice()],
    )?;
    if let Some(used) = step.used {
        db.execute("DELETE FROM secret_keys WHERE id = ?1 AND once = 1", [used])?;
    }
    if let Some((sealed, plain)) = &step.opened {
        db.execute(
            "INSERT OR IGNORE INTO secret_opened (sealed, plain) VALUES (?1, ?2)",
            params![sealed, plain.as_slice()],
        )?;
        db.execute(
            "DELETE FROM secret_opened WHERE id <= (SELECT max(id) FROM secret_opened) - ?1",
            [MOST_OPENED],
        )?;
    }
    Ok(())
}

pub(crate) fn opened(
    db: &Connection,
    sealed: &[u8],
) -> Result<Option<Zeroizing<Vec<u8>>>, StoreError> {
    let mut query = db.prepare_cached("SELECT plain FROM secret_opened WHERE sealed = ?1")?;
    let found = query.query_row([sealed], |row| row.get(0));
    Ok(found.optional()?.map(Zeroizing::new))
}

/// The person has another device, or none any more.
pub(crate) fn forget(db: &Connection, person: &str, device: u32) -> Result<(), StoreError> {
    db.execute(
        "DELETE FROM secret_sessions WHERE person = ?1 AND device = ?2",
        params![person, device],
    )?;
    Ok(())
}
