use std::path::Path;

use rusqlite::Connection;

use crate::{DbKey, schema};

/// # Panics
/// If the database cannot be changed.
pub fn back_to_version_9(path: &Path, key: &DbKey) {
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
