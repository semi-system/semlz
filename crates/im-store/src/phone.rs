//! Databases of phones with Android, one for each conversation. See "Phones with Android" in
//! docs/protocol/transfer.md.

use rusqlite::{Connection, MAIN_DB, config::DbConfig};

use crate::StoreError;

/// One message, as the phone keeps it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PhoneRow {
    /// In numbers of the phone's own.
    pub sender: i64,
    pub client_id: i64,
    /// 0 if the phone has none.
    pub server_id: i64,
    pub kind: i64,
    pub ts_ms: i64,
    pub text: String,
    /// Something with JSON in it.
    pub more: Vec<u8>,
}

/// Everything since `from_ms`, the oldest first. Nothing of it touches the disk.
pub fn read_phone_database(mut file: Vec<u8>, from_ms: i64) -> Result<Vec<PhoneRow>, StoreError> {
    // Says that there is a log beside it. In memory there can be none, and it is complete without.
    if let Some(versions @ [_, _]) = file.get_mut(18..20) {
        versions.fill(1);
    }
    let mut db = Connection::open_in_memory()?;
    let size = file.len();
    db.deserialize_read_exact(MAIN_DB, &*file, size, true)?;
    drop(file);
    // It comes from somewhere else, so nothing in it may do anything.
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
    let mut query = db.prepare(
        "SELECT coalesce(CAST(SenderId AS INTEGER), 0), coalesce(CAST(CliMsgId AS INTEGER), 0),
                coalesce(CAST(GlbMsgId AS INTEGER), 0), coalesce(CAST(MsgType AS INTEGER), 0),
                coalesce(CAST(TimeStamp AS INTEGER), 0), coalesce(CAST(MsgContent AS TEXT), ''),
                coalesce(CAST(BinNet AS BLOB), x'')
         FROM ChatContent WHERE TimeStamp >= ?1 ORDER BY TimeStamp",
    )?;
    let rows = query.query_map([from_ms], |row| {
        Ok(PhoneRow {
            sender: row.get(0)?,
            client_id: row.get(1)?,
            server_id: row.get(2)?,
            kind: row.get(3)?,
            ts_ms: row.get(4)?,
            text: String::from_utf8_lossy(row.get_ref(5)?.as_bytes()?).into_owned(),
            more: row.get(6)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}
