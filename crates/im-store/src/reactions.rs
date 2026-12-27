//! Kept by the message's id on the server rather than by row, because they travel in queues of
//! their own and may arrive first.

use im_model::{ConversationId, Reaction};
use rusqlite::{Connection, params};

use crate::conversations::find_or_create;
use crate::{ReactionEvent, StoreError};

/// Returns the conversations in which something changed.
pub(crate) fn apply(
    db: &Connection,
    batch: Vec<ReactionEvent>,
) -> Result<Vec<ConversationId>, StoreError> {
    let mut changed = Vec::new();
    for event in batch {
        let conversation = find_or_create(db, &event.conversation)?;
        let news = if event.icon.is_empty() {
            remove(db, conversation, &event)?
        } else {
            add(db, conversation, &event)?
        };
        if news && !changed.contains(&event.conversation) {
            changed.push(event.conversation);
        }
    }
    Ok(changed)
}

/// A removal takes all of a person's icons and leaves an empty one with its time, so that older
/// additions which arrive later are recognized.
fn remove(db: &Connection, conversation: i64, event: &ReactionEvent) -> Result<bool, StoreError> {
    let latest: Option<i64> = db
        .prepare_cached(
            "SELECT max(ts_ms) FROM reactions WHERE conversation = ?1 AND server_id = ?2 AND user_id = ?3",
        )?
        .query_row(params![conversation, event.server_id, event.user_id], |row| row.get(0))?;
    let ts_ms = event.ts_ms.unwrap_or(latest.unwrap_or(0));
    let removed = db
        .prepare_cached(
            "DELETE FROM reactions WHERE conversation = ?1 AND server_id = ?2 AND user_id = ?3
                 AND ts_ms <= ?4 AND icon <> ''",
        )?
        .execute(params![conversation, event.server_id, event.user_id, ts_ms])?;
    save(db, conversation, event, ts_ms)?;
    Ok(removed > 0)
}

fn add(db: &Connection, conversation: i64, event: &ReactionEvent) -> Result<bool, StoreError> {
    let removed: Option<i64> = db
        .prepare_cached(
            "SELECT max(ts_ms) FROM reactions WHERE conversation = ?1 AND server_id = ?2 AND user_id = ?3
                 AND icon = ''",
        )?
        .query_row(params![conversation, event.server_id, event.user_id], |row| row.get(0))?;
    // One made here a moment ago is newer than anything known, whatever the clocks say.
    let ts_ms = event.ts_ms.unwrap_or(removed.map_or(0, |ts| ts + 1));
    if removed.is_some_and(|removed| ts_ms <= removed) {
        return Ok(false);
    }
    let known = db
        .prepare_cached(
            "SELECT 1 FROM reactions WHERE conversation = ?1 AND server_id = ?2 AND user_id = ?3 AND icon = ?4",
        )?
        .exists(params![conversation, event.server_id, event.user_id, event.icon])?;
    save(db, conversation, event, ts_ms)?;
    Ok(!known)
}

fn save(
    db: &Connection,
    conversation: i64,
    event: &ReactionEvent,
    ts_ms: i64,
) -> Result<(), StoreError> {
    db.prepare_cached(
        "INSERT INTO reactions (conversation, server_id, user_id, icon, mine, ts_ms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT DO UPDATE SET ts_ms = max(ts_ms, excluded.ts_ms)",
    )?
    .execute(params![
        conversation,
        event.server_id,
        event.user_id,
        event.icon,
        event.mine,
        ts_ms
    ])?;
    Ok(())
}

/// The most frequent first, and among equals the earliest.
pub(crate) fn of(
    db: &Connection,
    conversation: i64,
    server_id: &str,
) -> Result<Vec<Reaction>, StoreError> {
    let mut query = db.prepare_cached(
        "SELECT icon, count(*), max(mine) FROM reactions
         WHERE conversation = ?1 AND server_id = ?2 AND icon <> ''
         GROUP BY icon ORDER BY count(*) DESC, min(ts_ms), icon",
    )?;
    let rows = query.query_map(params![conversation, server_id], |row| {
        Ok(Reaction {
            icon: row.get(0)?,
            count: row.get(1)?,
            mine: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}
