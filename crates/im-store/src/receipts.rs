use im_model::{ConversationId, Mention};
use rusqlite::{Connection, OptionalExtension, params};

use crate::conversations::find;
use crate::{Progress, Receipt, StoreError, messages};

/// Returns the conversations in which something changed.
pub(crate) fn apply(
    db: &Connection,
    batch: Vec<Receipt>,
) -> Result<Vec<ConversationId>, StoreError> {
    let mut changed = Vec::new();
    for receipt in batch {
        // Someone read what this computer has never seen.
        let Some(conversation) = find(db, &receipt.conversation)? else {
            continue;
        };
        let named: Option<i64> = match &receipt.server_id {
            Some(server_id) => db
                .prepare_cached(
                    "SELECT ts_ms FROM messages WHERE conversation = ?1 AND server_id = ?2",
                )?
                .query_row(params![conversation, server_id], |row| row.get(0))
                .optional()?,
            None => None,
        };
        let Some(ts_ms) = named.or(receipt.ts_ms) else {
            continue;
        };
        let mut news = 0;
        if receipt.progress == Progress::Seen {
            for person in &receipt.people {
                news += db
                    .prepare_cached(
                        "INSERT INTO seen (conversation, user_id, until_ms) VALUES (?1, ?2, ?3)
                         ON CONFLICT DO UPDATE SET until_ms = excluded.until_ms WHERE until_ms < excluded.until_ms",
                    )?
                    .execute(params![conversation, person, ts_ms])?;
            }
        }
        news += match receipt.progress {
            // Whoever has seen a message has also received it.
            Progress::Seen => db
                .prepare_cached(
                    "UPDATE conversations SET seen_ms = ?1, delivered_ms = max(delivered_ms, ?1)
                     WHERE id = ?2 AND seen_ms < ?1",
                )?
                .execute(params![ts_ms, conversation])?,
            Progress::Delivered => db
                .prepare_cached("UPDATE conversations SET delivered_ms = ?1 WHERE id = ?2 AND delivered_ms < ?1")?
                .execute(params![ts_ms, conversation])?,
            Progress::ReadByUs => {
                let unread = db
                    .prepare_cached("SELECT 1 FROM conversations WHERE id = ?1 AND unread > 0 AND last_ts_ms <= ?2")?
                    .exists(params![conversation, ts_ms])?;
                if unread {
                    messages::mark_seen(db, conversation)?;
                }
                usize::from(unread)
            }
        };
        if news > 0 && !changed.contains(&receipt.conversation) {
            changed.push(receipt.conversation);
        }
    }
    Ok(changed)
}

/// Who has seen how much of a group.
pub(crate) fn seen_in(
    db: &Connection,
    conversation: i64,
) -> Result<Vec<(String, i64)>, StoreError> {
    let mut query = db.prepare_cached(
        "SELECT user_id, until_ms FROM seen WHERE conversation = ?1 ORDER BY user_id",
    )?;
    let rows = query.query_map([conversation], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(crate) fn save_mentions(
    db: &Connection,
    message: i64,
    mentions: &[Mention],
) -> Result<(), StoreError> {
    for mention in mentions {
        db.prepare_cached("INSERT OR REPLACE INTO mentions (message, start, length, user_id) VALUES (?1, ?2, ?3, ?4)")?
            .execute(params![message, mention.start, mention.length, mention.user_id])?;
    }
    Ok(())
}

pub(crate) fn mentions_of(db: &Connection, message: i64) -> Result<Vec<Mention>, StoreError> {
    let mut query = db.prepare_cached(
        "SELECT start, length, user_id FROM mentions WHERE message = ?1 ORDER BY start",
    )?;
    let rows = query.query_map([message], |row| {
        Ok(Mention {
            start: row.get(0)?,
            length: row.get(1)?,
            user_id: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}
