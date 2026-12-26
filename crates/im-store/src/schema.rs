use std::path::Path;

use rusqlite::config::DbConfig;
use rusqlite::{Connection, OpenFlags};

use crate::{DbKey, StoreError, messages};

const VERSION: u32 = 2;

/// The first version. Later ones are made from it by `UPGRADES`, also in new files.
const CREATE: &str = "
CREATE TABLE conversations (
    id INTEGER PRIMARY KEY,
    kind INTEGER NOT NULL,
    remote_id TEXT NOT NULL,
    title TEXT NOT NULL DEFAULT '',
    peer_name TEXT NOT NULL DEFAULT '',
    last_message INTEGER,
    last_ts_ms INTEGER NOT NULL DEFAULT 0,
    preview TEXT NOT NULL DEFAULT '',
    unread INTEGER NOT NULL DEFAULT 0,
    UNIQUE (kind, remote_id)
) STRICT;
CREATE INDEX conversations_latest ON conversations (last_ts_ms DESC, id DESC);

CREATE TABLE messages (
    id INTEGER PRIMARY KEY,
    conversation INTEGER NOT NULL REFERENCES conversations (id),
    server_id TEXT,
    client_id INTEGER,
    sender_id TEXT NOT NULL,
    sender_name TEXT NOT NULL,
    body TEXT NOT NULL,
    kind INTEGER NOT NULL,
    ts_ms INTEGER NOT NULL,
    outgoing INTEGER NOT NULL,
    state INTEGER NOT NULL,
    raw TEXT
) STRICT;
CREATE UNIQUE INDEX messages_server ON messages (conversation, server_id) WHERE server_id IS NOT NULL;
CREATE INDEX messages_order ON messages (conversation, ts_ms, id);
CREATE INDEX messages_unconfirmed ON messages (client_id) WHERE server_id IS NULL;

CREATE VIRTUAL TABLE messages_text USING fts5 (body, content = '', contentless_delete = 1, prefix = '2 3');

CREATE TABLE cursors (
    cmd INTEGER NOT NULL,
    sub INTEGER NOT NULL,
    last_id TEXT NOT NULL,
    PRIMARY KEY (cmd, sub)
) STRICT;
";

/// Entry n leads from version n + 1 to the next.
/// `quiet` marks what was stored without being announced as new, `history` a queue whose first
/// reading has not reached its end.
const UPGRADES: [&str; 1] = ["
ALTER TABLE messages ADD COLUMN recalled INTEGER NOT NULL DEFAULT 0;
ALTER TABLE messages ADD COLUMN quiet INTEGER NOT NULL DEFAULT 0;
CREATE INDEX messages_quiet ON messages (conversation) WHERE quiet = 1;
ALTER TABLE cursors ADD COLUMN history INTEGER NOT NULL DEFAULT 0;
"];

/// Opens the connection that writes, and brings the database up to date.
pub(crate) fn open_writer(path: &Path, key: &DbKey) -> Result<Connection, StoreError> {
    let mut db = Connection::open(path)?;
    // Closing normally folds a leftover log into the file. Not before we know the file is ours.
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
    unlock(&db, key)?;
    // Both checks come before anything that could write to the file.
    let version: u32 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version > VERSION {
        return Err(StoreError::NewerSchema(version));
    }
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, false)?;
    db.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON;
         PRAGMA temp_store = MEMORY; PRAGMA cache_size = -4096; PRAGMA busy_timeout = 5000;",
    )?;
    let transaction = db.transaction()?;
    if version == 0 {
        transaction.execute_batch(CREATE)?;
    }
    for upgrade in UPGRADES.iter().skip(version.saturating_sub(1) as usize) {
        transaction.execute_batch(upgrade)?;
    }
    transaction.pragma_update(None, "user_version", VERSION)?;
    // Whatever was being sent when the application ended may or may not have arrived.
    messages::doubt_sends(&transaction)?;
    transaction.commit()?;
    Ok(db)
}

pub(crate) fn open_reader(path: &Path, key: &DbKey) -> Result<Connection, StoreError> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    unlock(&db, key)?;
    db.execute_batch(
        "PRAGMA temp_store = MEMORY; PRAGMA cache_size = -2048; PRAGMA busy_timeout = 5000;",
    )?;
    Ok(db)
}

pub(crate) fn unlock(db: &Connection, key: &DbKey) -> Result<(), StoreError> {
    // A wrong key is an answer we handle, not something for the library to print.
    db.execute_batch("PRAGMA cipher_log_level = NONE")?;
    db.execute_batch(&key.pragma())?;
    // The key is only tried when something is read.
    db.query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))?;
    Ok(())
}
