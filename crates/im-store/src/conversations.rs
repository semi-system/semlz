use im_model::{ConversationId, ConversationKind, ConversationSummary};
use rusqlite::{Connection, OptionalExtension, params};

use crate::StoreError;

pub(crate) fn kind_number(kind: ConversationKind) -> i64 {
    match kind {
        ConversationKind::Direct => 0,
        ConversationKind::Group => 1,
    }
}

pub(crate) fn kind_from(number: i64) -> ConversationKind {
    if number == 0 {
        ConversationKind::Direct
    } else {
        ConversationKind::Group
    }
}

pub(crate) fn find(db: &Connection, id: &ConversationId) -> Result<Option<i64>, StoreError> {
    let mut query =
        db.prepare_cached("SELECT id FROM conversations WHERE kind = ?1 AND remote_id = ?2")?;
    let row = query.query_row(params![kind_number(id.kind), id.remote_id], |row| {
        row.get(0)
    });
    Ok(row.optional()?)
}

pub(crate) fn find_or_create(db: &Connection, id: &ConversationId) -> Result<i64, StoreError> {
    if let Some(row) = find(db, id)? {
        return Ok(row);
    }
    db.prepare_cached("INSERT INTO conversations (kind, remote_id) VALUES (?1, ?2)")?
        .execute(params![kind_number(id.kind), id.remote_id])?;
    Ok(db.last_insert_rowid())
}

pub(crate) fn upsert_titles(
    db: &Connection,
    titles: &[(ConversationId, String)],
) -> Result<(), StoreError> {
    let mut update = db.prepare_cached(
        "INSERT INTO conversations (kind, remote_id, title) VALUES (?1, ?2, ?3)
         ON CONFLICT DO UPDATE SET title = excluded.title WHERE title <> excluded.title",
    )?;
    for (id, title) in titles {
        update.execute(params![kind_number(id.kind), id.remote_id, title])?;
    }
    Ok(())
}

pub(crate) fn mark_read(db: &Connection, id: &ConversationId) -> Result<(), StoreError> {
    db.prepare_cached("UPDATE conversations SET unread = 0 WHERE kind = ?1 AND remote_id = ?2")?
        .execute(params![kind_number(id.kind), id.remote_id])?;
    Ok(())
}

pub(crate) fn list(db: &Connection) -> Result<Vec<ConversationSummary>, StoreError> {
    let mut query = db.prepare_cached(
        "SELECT kind, remote_id, iif(title <> '', title, peer_name), preview, last_ts_ms, unread
         FROM conversations WHERE last_message IS NOT NULL ORDER BY last_ts_ms DESC, id DESC",
    )?;
    let rows = query.query_map([], |row| {
        let kind = kind_from(row.get(0)?);
        Ok(ConversationSummary {
            id: ConversationId {
                kind,
                remote_id: row.get(1)?,
            },
            title: row.get(2)?,
            preview: row.get(3)?,
            last_ts_ms: row.get(4)?,
            unread: row.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}
