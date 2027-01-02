use std::path::Path;

use rusqlite::Connection;

use crate::{DbKey, schema};

/// # Panics
/// If the database cannot be changed.
pub fn back_to_version_10(path: &Path, key: &DbKey) {
    let db = Connection::open(path).unwrap();
    schema::unlock(&db, key).unwrap();
    db.execute_batch("DROP INDEX messages_client; ALTER TABLE messages DROP COLUMN removed; DROP TABLE secret_keys; DROP TABLE secret_sessions; DROP TABLE secret_opened; DROP TABLE kept; DROP TABLE later; ALTER TABLE conversations DROP COLUMN aside; PRAGMA user_version = 10")
        .unwrap();
}

/// # Panics
/// If the database cannot be changed.
pub fn back_to_version_9(path: &Path, key: &DbKey) {
    back_to_version_10(path, key);
    let db = Connection::open(path).unwrap();
    schema::unlock(&db, key).unwrap();
    db.execute_batch("DROP TABLE seen; PRAGMA user_version = 9")
        .unwrap();
}

/// # Panics
/// If the database cannot be changed.
pub fn back_to_version_8(path: &Path, key: &DbKey) {
    back_to_version_9(path, key);
    let db = Connection::open(path).unwrap();
    schema::unlock(&db, key).unwrap();
    db.execute_batch(
        "ALTER TABLE conversations DROP COLUMN hidden; ALTER TABLE conversations DROP COLUMN lifetime_ms;
         DROP INDEX messages_expiring; ALTER TABLE messages DROP COLUMN expires_ms; DROP TABLE hidden_pin;
         PRAGMA user_version = 8",
    )
    .unwrap();
}

/// # Panics
/// If the database cannot be changed.
pub fn back_to_version_7(path: &Path, key: &DbKey) {
    back_to_version_8(path, key);
    let db = Connection::open(path).unwrap();
    schema::unlock(&db, key).unwrap();
    db.execute_batch("ALTER TABLE conversations DROP COLUMN listed; PRAGMA user_version = 7")
        .unwrap();
}

/// # Panics
/// If the database cannot be changed.
pub fn back_to_version_6(path: &Path, key: &DbKey) {
    back_to_version_7(path, key);
    let db = Connection::open(path).unwrap();
    schema::unlock(&db, key).unwrap();
    db.execute_batch("DROP TABLE styles; PRAGMA user_version = 6")
        .unwrap();
}

/// # Panics
/// If the database cannot be changed.
pub fn back_to_version_5(path: &Path, key: &DbKey) {
    back_to_version_6(path, key);
    let db = Connection::open(path).unwrap();
    schema::unlock(&db, key).unwrap();
    db.execute_batch(
        "ALTER TABLE conversations DROP COLUMN marked; ALTER TABLE conversations DROP COLUMN cleared_ms;
         PRAGMA user_version = 5",
    )
    .unwrap();
}

/// # Panics
/// If the database cannot be changed.
pub fn back_to_version_4(path: &Path, key: &DbKey) {
    back_to_version_5(path, key);
    let db = Connection::open(path).unwrap();
    schema::unlock(&db, key).unwrap();
    db.execute_batch("ALTER TABLE attachments DROP COLUMN checksum; PRAGMA user_version = 4")
        .unwrap();
}

/// # Panics
/// If the database cannot be changed.
pub fn back_to_version_3(path: &Path, key: &DbKey) {
    back_to_version_4(path, key);
    let db = Connection::open(path).unwrap();
    schema::unlock(&db, key).unwrap();
    db.execute_batch(
        "DROP TABLE labels; ALTER TABLE conversations DROP COLUMN label;
         ALTER TABLE conversations DROP COLUMN pinned; ALTER TABLE conversations DROP COLUMN muted_until_ms;
         PRAGMA user_version = 3",
    )
    .unwrap();
}

/// # Panics
/// If the database cannot be changed.
pub fn back_to_version_2(path: &Path, key: &DbKey) {
    back_to_version_3(path, key);
    let db = Connection::open(path).unwrap();
    schema::unlock(&db, key).unwrap();
    db.execute_batch(
        "DROP TABLE attachments; DROP TABLE quotes; DROP TABLE reactions; DROP TABLE hidden; DROP TABLE mentions;
         DROP TABLE facts; ALTER TABLE conversations DROP COLUMN avatar;
         ALTER TABLE conversations DROP COLUMN delivered_ms; ALTER TABLE conversations DROP COLUMN seen_ms;
         PRAGMA user_version = 2",
    )
    .unwrap();
}

/// # Panics
/// If the database cannot be changed.
pub fn back_to_version_1(path: &Path, key: &DbKey) {
    back_to_version_2(path, key);
    let db = Connection::open(path).unwrap();
    schema::unlock(&db, key).unwrap();
    db.execute_batch(
        "DROP INDEX messages_quiet; ALTER TABLE messages DROP COLUMN quiet;
         ALTER TABLE messages DROP COLUMN recalled; ALTER TABLE cursors DROP COLUMN history;
         PRAGMA user_version = 1",
    )
    .unwrap();
}

/// # Panics
/// If the database cannot be opened.
pub fn set_schema_version(path: &Path, key: &DbKey, version: u32) {
    let db = Connection::open(path).unwrap();
    schema::unlock(&db, key).unwrap();
    db.pragma_update(None, "user_version", version).unwrap();
}

/// What a phone would have for a conversation.
///
/// # Panics
/// If the database cannot be made.
pub fn phone_database(rows: &[crate::PhoneRow]) -> Vec<u8> {
    let mut db = Connection::open_in_memory().unwrap();
    db.execute_batch(
        "CREATE TABLE ChatContent (SenderId INTEGER, CliMsgId INTEGER, GlbMsgId INTEGER, MsgStatus INTEGER,
         MsgType INTEGER, TimeStamp INTEGER, MsgContent TEXT, BinNet BLOB)",
    )
    .unwrap();
    for row in rows {
        // Phones leave out what is empty.
        let more = (!row.more.is_empty()).then_some(&row.more);
        db.execute(
            "INSERT INTO ChatContent VALUES (?1, ?2, ?3, 5, ?4, ?5, ?6, ?7)",
            rusqlite::params![
                row.sender,
                row.client_id,
                row.server_id,
                row.kind,
                row.ts_ms,
                row.text,
                more
            ],
        )
        .unwrap();
    }
    db.serialize(rusqlite::MAIN_DB).unwrap().to_vec()
}
