use std::path::Path;

use rusqlite::config::DbConfig;
use rusqlite::{Connection, OpenFlags};
use zeroize::Zeroizing;

use crate::{DbKey, StoreError, messages};

const VERSION: u32 = 14;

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
/// `delivered_ms` and `seen_ms` tell how far the other person has got.
/// `hidden` names messages that were removed here and must not return, and `facts` holds single values.
/// `listed` tells whether the person is a friend, or we are in the group. The names of others stay.
/// `lifetime_ms` is how long new messages of a conversation stay, `expires_ms` when one of them goes.
/// What is not later than `cleared_ms` was removed here by the person and stays away.
/// `pinned` is the place among the pinned ones, starting at 1, or 0.
const UPGRADES: [&str; 13] = [
    "
ALTER TABLE messages ADD COLUMN recalled INTEGER NOT NULL DEFAULT 0;
ALTER TABLE messages ADD COLUMN quiet INTEGER NOT NULL DEFAULT 0;
CREATE INDEX messages_quiet ON messages (conversation) WHERE quiet = 1;
ALTER TABLE cursors ADD COLUMN history INTEGER NOT NULL DEFAULT 0;
",
    "
ALTER TABLE conversations ADD COLUMN avatar TEXT NOT NULL DEFAULT '';
ALTER TABLE conversations ADD COLUMN delivered_ms INTEGER NOT NULL DEFAULT 0;
ALTER TABLE conversations ADD COLUMN seen_ms INTEGER NOT NULL DEFAULT 0;
CREATE TABLE attachments (
    message INTEGER PRIMARY KEY REFERENCES messages (id) ON DELETE CASCADE,
    url TEXT NOT NULL,
    thumb TEXT NOT NULL,
    name TEXT NOT NULL,
    size INTEGER NOT NULL,
    width INTEGER NOT NULL,
    height INTEGER NOT NULL,
    duration_ms INTEGER NOT NULL,
    album TEXT NOT NULL,
    album_place INTEGER NOT NULL,
    album_count INTEGER NOT NULL,
    sticker INTEGER,
    sticker_category INTEGER,
    sticker_style INTEGER
) STRICT;
CREATE TABLE quotes (
    message INTEGER PRIMARY KEY REFERENCES messages (id) ON DELETE CASCADE,
    server_id TEXT NOT NULL,
    client_id TEXT NOT NULL,
    sender_id TEXT NOT NULL,
    sender_name TEXT NOT NULL,
    text TEXT NOT NULL,
    kind INTEGER NOT NULL
) STRICT;
CREATE TABLE mentions (
    message INTEGER NOT NULL REFERENCES messages (id) ON DELETE CASCADE,
    start INTEGER NOT NULL,
    length INTEGER NOT NULL,
    user_id TEXT NOT NULL,
    PRIMARY KEY (message, start)
) STRICT, WITHOUT ROWID;
CREATE TABLE reactions (
    conversation INTEGER NOT NULL REFERENCES conversations (id),
    server_id TEXT NOT NULL,
    user_id TEXT NOT NULL,
    icon TEXT NOT NULL,
    mine INTEGER NOT NULL,
    ts_ms INTEGER NOT NULL,
    PRIMARY KEY (conversation, server_id, user_id, icon)
) STRICT, WITHOUT ROWID;
CREATE TABLE hidden (
    conversation INTEGER NOT NULL REFERENCES conversations (id),
    server_id TEXT NOT NULL,
    PRIMARY KEY (conversation, server_id)
) STRICT, WITHOUT ROWID;
CREATE TABLE facts (
    name TEXT PRIMARY KEY,
    value INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
",
    "
ALTER TABLE conversations ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;
ALTER TABLE conversations ADD COLUMN muted_until_ms INTEGER NOT NULL DEFAULT 0;
ALTER TABLE conversations ADD COLUMN label INTEGER;
CREATE TABLE labels (
    id INTEGER PRIMARY KEY,
    place INTEGER NOT NULL,
    name TEXT NOT NULL,
    color TEXT NOT NULL
) STRICT;
",
    "
ALTER TABLE attachments ADD COLUMN checksum TEXT NOT NULL DEFAULT '';
",
    "
ALTER TABLE conversations ADD COLUMN marked INTEGER NOT NULL DEFAULT 0;
ALTER TABLE conversations ADD COLUMN cleared_ms INTEGER NOT NULL DEFAULT 0;
",
    "
CREATE TABLE styles (
    message INTEGER NOT NULL REFERENCES messages (id) ON DELETE CASCADE,
    start INTEGER NOT NULL,
    length INTEGER NOT NULL,
    look TEXT NOT NULL,
    PRIMARY KEY (message, start, length, look)
) STRICT, WITHOUT ROWID;
",
    "
ALTER TABLE conversations ADD COLUMN listed INTEGER NOT NULL DEFAULT 1;
",
    "
ALTER TABLE conversations ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0;
ALTER TABLE conversations ADD COLUMN lifetime_ms INTEGER NOT NULL DEFAULT 0;
ALTER TABLE messages ADD COLUMN expires_ms INTEGER NOT NULL DEFAULT 0;
CREATE INDEX messages_expiring ON messages (expires_ms) WHERE expires_ms > 0;
CREATE TABLE hidden_pin (pin TEXT NOT NULL) STRICT;
",
    "
CREATE TABLE seen (
    conversation INTEGER NOT NULL REFERENCES conversations (id),
    user_id TEXT NOT NULL,
    until_ms INTEGER NOT NULL,
    PRIMARY KEY (conversation, user_id)
) STRICT, WITHOUT ROWID;
",
    "
CREATE TABLE kept (
    name TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT, WITHOUT ROWID;
CREATE TABLE later (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    conversation INTEGER NOT NULL REFERENCES conversations (id),
    due_ms INTEGER NOT NULL,
    body TEXT NOT NULL,
    looks TEXT NOT NULL,
    missed INTEGER NOT NULL DEFAULT 0
) STRICT;
ALTER TABLE conversations ADD COLUMN aside INTEGER NOT NULL DEFAULT 0;
",
    "
CREATE TABLE secret_keys (
    id INTEGER PRIMARY KEY,
    once INTEGER NOT NULL,
    secret BLOB NOT NULL
) STRICT;
CREATE TABLE secret_sessions (
    person TEXT NOT NULL,
    device INTEGER NOT NULL,
    session BLOB NOT NULL,
    PRIMARY KEY (person, device)
) STRICT, WITHOUT ROWID;
CREATE TABLE secret_opened (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    sealed BLOB NOT NULL UNIQUE,
    plain BLOB NOT NULL
) STRICT;
",
    // Whether somebody has removed it here, and may still want it back.
    "
ALTER TABLE messages ADD COLUMN removed INTEGER NOT NULL DEFAULT 0;
",
    // Every new message is looked for under the number that its sender gave it.
    "
CREATE INDEX messages_client ON messages (conversation, client_id);
",
];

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
    bring_up_to_date(&transaction, version)?;
    // Whatever was being sent when the application ended may or may not have arrived.
    messages::doubt_sends(&transaction)?;
    transaction.commit()?;
    Ok(db)
}

/// From the version it has, or from 0 if there is nothing in it yet.
pub(crate) fn bring_up_to_date(db: &Connection, version: u32) -> Result<(), StoreError> {
    if version > VERSION {
        return Err(StoreError::NewerSchema(version));
    }
    if version == 0 {
        db.execute_batch(CREATE)?;
    }
    for upgrade in UPGRADES.iter().skip(version.saturating_sub(1) as usize) {
        db.execute_batch(upgrade)?;
    }
    Ok(db.pragma_update(None, "user_version", VERSION)?)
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
    let mut sql = Zeroizing::new(String::with_capacity(96));
    for part in ["PRAGMA key = \"", &key.text(), "\""] {
        sql.push_str(part);
    }
    db.execute_batch(&sql)?;
    // The key is only tried when something is read.
    db.query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))?;
    Ok(())
}
