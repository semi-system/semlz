use std::path::Path;

use rusqlite::Connection;

use crate::{DbKey, schema};

/// # Panics
/// If the database cannot be opened.
pub fn set_schema_version(path: &Path, key: &DbKey, version: u32) {
    let db = Connection::open(path).unwrap();
    schema::unlock(&db, key).unwrap();
    db.pragma_update(None, "user_version", version).unwrap();
}
