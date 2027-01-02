use im_model::{
    Attachment, Content, ConversationId, ConversationKind, END_TO_END, MessageKind, MessageRow,
    MessageState, ONLY_NUMBERED_HERE, Reached,
};
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::content::{self, kind_from, kind_number, save_attachment, save_quote};
use crate::conversations::{find, find_or_create};
use crate::fold::fold;
use crate::reactions;
use crate::receipts;
use crate::{IncomingMessage, Recalled, StoreError};

const COLUMNS: &str =
    "m.id, m.server_id, m.client_id, m.sender_id, m.sender_name, m.body, m.kind, m.ts_ms,
    m.outgoing, m.state, m.recalled, coalesce(p.avatar, ''),
    iif(m.outgoing = 0 OR m.server_id IS NULL, 0,
        (m.ts_ms <= k.seen_ms) + (m.ts_ms <= k.delivered_ms)), m.expires_ms, m.removed";

/// A query for whole messages, up to where conditions follow. `source` calls them `m`.
fn select(source: &str) -> String {
    let (columns, joins) = (content::COLUMNS, content::JOINS);
    let sender = "LEFT JOIN conversations p ON p.kind = 0 AND p.remote_id = m.sender_id
         JOIN conversations k ON k.id = m.conversation";
    format!("SELECT {COLUMNS}, {columns} FROM {source} {joins} {sender} ")
}

pub(crate) fn state_number(state: MessageState) -> i64 {
    match state {
        MessageState::Sending => 0,
        MessageState::Sent => 1,
        MessageState::Failed => 2,
        MessageState::Uncertain => 3,
    }
}

/// Follows "Recognizing duplicates" in docs/protocol/messages.md.
pub(crate) fn apply(
    db: &Connection,
    batch: Vec<IncomingMessage>,
) -> Result<Vec<ConversationId>, StoreError> {
    let mut changed = Vec::new();
    for message in batch {
        if message.server_id.is_empty() || message.server_id == "0" {
            return Err(StoreError::InvalidMessage);
        }
        let conversation = find_or_create(db, &message.conversation)?;
        if is_hidden(db, conversation, &message)?
            || is_cleared(db, conversation, &message)?
            || is_over(&message)
        {
            continue;
        }
        if let Some(target) = &message.recalls {
            if recall(db, conversation, target, &message)?
                && !changed.contains(&message.conversation)
            {
                changed.push(message.conversation);
            }
            continue;
        }
        if message.server_id.starts_with(ONLY_NUMBERED_HERE)
            && is_known_by_sender(db, conversation, &message)?
        {
            if mend(db, conversation, &message)? && !changed.contains(&message.conversation) {
                changed.push(message.conversation);
            }
            continue;
        }
        if has_server_id(db, conversation, &message.server_id)? {
            let timed = adopt_time(db, conversation, &message)?;
            let filled = fill_in(db, conversation, &message)?;
            let announced = announce(db, conversation, &message)?;
            let mended = mend(db, conversation, &message)?;
            if !(timed || filled || announced || mended) {
                continue;
            }
            if !changed.contains(&message.conversation) {
                changed.push(message.conversation);
            }
            continue;
        }
        if replace_unreadable(db, conversation, &message)? {
            if !changed.contains(&message.conversation) {
                changed.push(message.conversation);
            }
            continue;
        }
        if confirm(db, conversation, &message)? {
            find_latest(db, conversation)?;
            mark_unread(db, conversation, &message)?;
        } else {
            let row = insert(db, conversation, &message)?;
            update_summary(db, conversation, row, &message)?;
        }
        if !changed.contains(&message.conversation) {
            changed.push(message.conversation);
        }
    }
    Ok(changed)
}

const UNREADABLE: &str =
    "SELECT id FROM messages WHERE conversation = ?1 AND client_id = ?2 AND sender_id = ?3 AND kind = ?4
         AND body = ?5 AND recalled = 0 LIMIT 1";

/// Whoever wrote in secret sends it again if we could not open it, under a new id. It goes where the first one stands.
fn replace_unreadable(
    db: &Connection,
    conversation: i64,
    message: &IncomingMessage,
) -> Result<bool, StoreError> {
    let Some(client_id) = message
        .client_id
        .filter(|_| message.kind != MessageKind::Unsupported)
    else {
        return Ok(false);
    };
    let first: Option<i64> = db
        .prepare_cached(UNREADABLE)?
        .query_row(
            params![
                conversation,
                client_id.cast_signed(),
                message.sender_id,
                kind_number(MessageKind::Unsupported),
                END_TO_END
            ],
            |row| row.get(0),
        )
        .optional()?;
    let Some(row) = first else {
        return Ok(false);
    };
    db.prepare_cached(
        "UPDATE messages SET server_id = ?1, kind = ?2, body = ?3, raw = NULL WHERE id = ?4",
    )?
    .execute(params![
        message.server_id,
        kind_number(message.kind),
        message.body,
        row
    ])?;
    index_text(db, row, &message.body)?;
    save_extras(db, row, message)?;
    db.prepare_cached("UPDATE conversations SET preview = ?1 WHERE last_message = ?2")?
        .execute(params![message.body, row])?;
    Ok(true)
}

/// Whether the message, or the one it takes back, was removed here by the person.
fn is_hidden(
    db: &Connection,
    conversation: i64,
    message: &IncomingMessage,
) -> Result<bool, StoreError> {
    let target = message.recalls.as_ref();
    let server_id = target.map_or(Some(&message.server_id), |target| target.server_id.as_ref());
    let mut query =
        db.prepare_cached("SELECT 1 FROM hidden WHERE conversation = ?1 AND server_id = ?2")?;
    Ok(query.exists(params![conversation, server_id])?)
}

/// Whether it belongs to what was removed here as a whole.
fn is_cleared(
    db: &Connection,
    conversation: i64,
    message: &IncomingMessage,
) -> Result<bool, StoreError> {
    let mut query = db.prepare_cached(
        "SELECT 1 FROM conversations WHERE id = ?1 AND cleared_ms > 0 AND cleared_ms >= ?2",
    )?;
    Ok(query.exists(params![conversation, message.ts_ms])?)
}

/// Whether its time had passed before it came here.
fn is_over(message: &IncomingMessage) -> bool {
    let now = std::time::UNIX_EPOCH.elapsed().unwrap_or_default();
    let now_ms = i64::try_from(now.as_millis()).unwrap_or(i64::MAX);
    let end = expiry(message.ts_ms, message.lifetime_ms);
    end > 0 && end <= now_ms
}

/// 0 is never.
fn expiry(ts_ms: i64, lifetime_ms: i64) -> i64 {
    if lifetime_ms > 0 {
        ts_ms.saturating_add(lifetime_ms)
    } else {
        0
    }
}

pub(crate) fn next_expiry(db: &Connection) -> Result<Option<i64>, StoreError> {
    let mut query =
        db.prepare_cached("SELECT min(expires_ms) FROM messages WHERE expires_ms > 0")?;
    Ok(query.query_row([], |row| row.get(0))?)
}

pub(crate) fn expire(db: &Connection, now_ms: i64) -> Result<Vec<ConversationId>, StoreError> {
    const OVER: &str = "SELECT id FROM messages WHERE expires_ms > 0 AND expires_ms <= ?1";
    let conversations: Vec<(i64, i64, String)> = {
        let mut query = db.prepare_cached(
            "SELECT DISTINCT c.id, c.kind, c.remote_id FROM messages m JOIN conversations c ON c.id = m.conversation
             WHERE m.expires_ms > 0 AND m.expires_ms <= ?1",
        )?;
        let rows = query.query_map([now_ms], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        rows.collect::<Result<_, _>>()?
    };
    if conversations.is_empty() {
        return Ok(Vec::new());
    }
    db.execute(
        "DELETE FROM reactions WHERE (conversation, server_id) IN
             (SELECT conversation, server_id FROM messages WHERE expires_ms > 0 AND expires_ms <= ?1)",
        [now_ms],
    )?;
    db.execute(
        &format!("DELETE FROM messages_text WHERE rowid IN ({OVER})"),
        [now_ms],
    )?;
    db.execute(
        &format!("DELETE FROM messages WHERE id IN ({OVER})"),
        [now_ms],
    )?;
    let mut changed = Vec::new();
    for (row, kind, remote_id) in conversations {
        find_latest(db, row)?;
        db.prepare_cached(
            "UPDATE conversations SET unread = min(unread, (SELECT count(*) FROM messages
             WHERE conversation = ?1 AND outgoing = 0 AND quiet = 0)) WHERE id = ?1",
        )?
        .execute([row])?;
        let kind = crate::conversations::kind_from(kind);
        changed.push(ConversationId { kind, remote_id });
    }
    Ok(changed)
}

/// Removes everything in the conversation. It does not come back, except for what is new.
pub(crate) fn clear(db: &Connection, id: &ConversationId) -> Result<(), StoreError> {
    let Some(conversation) = find(db, id)? else {
        return Ok(());
    };
    db.execute(
        "UPDATE conversations SET cleared_ms = max(cleared_ms,
             (SELECT coalesce(max(ts_ms), 0) FROM messages WHERE conversation = ?1)),
             last_message = NULL, last_ts_ms = 0, preview = '', unread = 0, marked = 0
         WHERE id = ?1",
        [conversation],
    )?;
    db.execute(
        "DELETE FROM messages_text WHERE rowid IN (SELECT id FROM messages WHERE conversation = ?1)",
        [conversation],
    )?;
    db.execute(
        "DELETE FROM reactions WHERE conversation = ?1",
        [conversation],
    )?;
    db.execute(
        "DELETE FROM messages WHERE conversation = ?1",
        [conversation],
    )?;
    Ok(())
}

/// Marks the message as taken back and keeps what it said. Whether anything changed.
fn recall(
    db: &Connection,
    conversation: i64,
    target: &Recalled,
    event: &IncomingMessage,
) -> Result<bool, StoreError> {
    let known: Option<(i64, bool)> = db
        .prepare_cached(
            "SELECT id, recalled FROM messages WHERE conversation = ?1
                 AND (server_id = ?2 OR (client_id = ?3 AND outgoing = ?4 AND (outgoing = 1 OR sender_id = ?5)
                      AND (?2 IS NULL OR server_id IS NULL)))
             ORDER BY server_id IS ?2 DESC LIMIT 1",
        )?
        .query_row(
            params![
                conversation,
                target.server_id,
                target.client_id.map(u64::cast_signed),
                event.outgoing,
                event.sender_id
            ],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    match (known, &target.server_id) {
        (Some((_, true)), _) | (None, None) => return Ok(false),
        (Some((row, false)), _) => {
            db.prepare_cached("UPDATE messages SET recalled = 1 WHERE id = ?1")?
                .execute([row])?;
        }
        (None, Some(server_id)) => {
            // It never reached us. The gap is shown all the same, as everywhere else.
            let gap = IncomingMessage {
                server_id: server_id.clone(),
                client_id: target.client_id,
                body: String::new(),
                raw: None,
                kind: MessageKind::Text,
                attachment: None,
                quote: None,
                mentions: Vec::new(),
                styles: Vec::new(),
                ..event.clone()
            };
            let row = insert(db, conversation, &gap)?;
            db.prepare_cached("UPDATE messages SET recalled = 1 WHERE id = ?1")?
                .execute([row])?;
            set_latest(db, conversation, row, gap.ts_ms, "")?;
        }
    }
    Ok(true)
}

/// A message that was stored as history, but now arrives as news, has to be noticed after all.
fn announce(
    db: &Connection,
    conversation: i64,
    message: &IncomingMessage,
) -> Result<bool, StoreError> {
    if !message.live || message.outgoing {
        return Ok(false);
    }
    let quiet = db
        .prepare_cached(
            "UPDATE messages SET quiet = 0 WHERE conversation = ?1 AND server_id = ?2 AND quiet = 1",
        )?
        .execute(params![conversation, message.server_id])?;
    if quiet > 0 {
        mark_unread(db, conversation, message)?;
    }
    Ok(quiet > 0)
}

/// What came later than that message has not been seen yet.
pub(crate) fn mark_seen_until(
    db: &Connection,
    conversation: i64,
    row: i64,
) -> Result<(), StoreError> {
    db.prepare_cached(
        "UPDATE conversations SET marked = 0, unread = min(unread, (SELECT count(*) FROM messages
         WHERE conversation = ?1 AND id > ?2 AND outgoing = 0 AND quiet = 0)) WHERE id = ?1",
    )?
    .execute([conversation, row])?;
    db.prepare_cached(
        "UPDATE messages SET quiet = 0 WHERE conversation = ?1 AND quiet = 1 AND id <= ?2",
    )?
    .execute([conversation, row])?;
    Ok(())
}

/// Everything in the conversation has been seen, so nothing of it can become news later.
pub(crate) fn mark_seen(db: &Connection, conversation: i64) -> Result<(), StoreError> {
    db.prepare_cached("UPDATE conversations SET unread = 0, marked = 0 WHERE id = ?1")?
        .execute([conversation])?;
    db.prepare_cached("UPDATE messages SET quiet = 0 WHERE conversation = ?1 AND quiet = 1")?
        .execute([conversation])?;
    Ok(())
}

/// Gives a message that was taken back before it arrived what it said, should it still come.
fn fill_in(
    db: &Connection,
    conversation: i64,
    message: &IncomingMessage,
) -> Result<bool, StoreError> {
    let row: Option<i64> = db
        .prepare_cached(
            "SELECT id FROM messages
             WHERE conversation = ?1 AND server_id = ?2 AND recalled = 1 AND body = '' AND kind = 0",
        )?
        .query_row(params![conversation, message.server_id], |row| row.get(0))
        .optional()?;
    let Some(row) = row.filter(|_| !message.body.is_empty() || message.kind != MessageKind::Text)
    else {
        return Ok(false);
    };
    db.prepare_cached(
        "UPDATE messages SET body = ?1, kind = ?2, raw = ?3, ts_ms = ?4, sender_id = ?5, sender_name = ?6
         WHERE id = ?7",
    )?
    .execute(params![
        message.body,
        kind_number(message.kind),
        message.raw,
        message.ts_ms,
        message.sender_id,
        message.sender_name,
        row
    ])?;
    save_extras(db, row, message)?;
    find_latest(db, conversation)?;
    Ok(true)
}

const OPEN: &str = "%1$s";

/// What is shown of such words until they are mended, which most never are: only new messages come again. The first place
/// is for whoever did it, but in what the service draws it is for what it is about, and that is lost.
pub(crate) fn without_gaps(words: String, kind: MessageKind, who: &str) -> String {
    match kind {
        MessageKind::Notice if words.contains(OPEN) => {
            words.replace(OPEN, who).replace("%2$s", "…").trim().into()
        }
        MessageKind::Drawn if words.contains(OPEN) => {
            let words = words.replace(OPEN, "").replace("%2$s", "");
            words.trim_matches([' ', ':', '–']).into()
        }
        _ => words,
    }
}

/// Earlier versions kept the words of the service with places left open in them, such as `%1$s`. Now that the message
/// comes again, they are written as they should be.
fn mend(db: &Connection, conversation: i64, message: &IncomingMessage) -> Result<bool, StoreError> {
    if message.body.contains(OPEN) || message.body.is_empty() {
        return Ok(false);
    }
    let row: Option<i64> = db
        .prepare_cached(
            "SELECT id FROM messages WHERE conversation = ?1 AND ts_ms = ?2 AND kind = ?3 AND (server_id = ?5 OR client_id = ?6)
                 AND (instr(body, ?4) > 0 OR (?7 AND NOT EXISTS (SELECT 1 FROM attachments WHERE message = messages.id)))",
        )?
        .query_row(
            params![
                conversation,
                message.ts_ms,
                kind_number(message.kind),
                OPEN,
                message.server_id,
                message.client_id.map(u64::cast_signed),
                message.kind == MessageKind::Drawn && message.attachment.is_some(),
            ],
            |row| row.get(0),
        )
        .optional()?;
    let Some(row) = row else {
        return Ok(false);
    };
    save_attachment(db, row, message.attachment.as_ref())?;
    db.prepare_cached("UPDATE messages SET body = ?1 WHERE id = ?2")?
        .execute(params![message.body, row])?;
    db.execute("DELETE FROM messages_text WHERE rowid = ?1", [row])?;
    index_text(db, row, &message.body)?;
    find_latest(db, conversation)?;
    Ok(true)
}

/// Whether the message is here under the number that its sender gave it. The time narrows the search down.
fn is_known_by_sender(
    db: &Connection,
    conversation: i64,
    message: &IncomingMessage,
) -> Result<bool, StoreError> {
    const DAY_MS: i64 = 24 * 3600 * 1000;
    let mut query = db.prepare_cached(
        "SELECT 1 FROM messages WHERE conversation = ?1 AND ts_ms BETWEEN ?2 AND ?3 AND client_id = ?4",
    )?;
    let number = message.client_id.map(u64::cast_signed);
    let (from, to) = (message.ts_ms - DAY_MS, message.ts_ms + DAY_MS);
    Ok(query.exists(params![conversation, from, to, number])?)
}

fn has_server_id(db: &Connection, conversation: i64, server_id: &str) -> Result<bool, StoreError> {
    let mut query =
        db.prepare_cached("SELECT 1 FROM messages WHERE conversation = ?1 AND server_id = ?2")?;
    Ok(query.exists(params![conversation, server_id])?)
}

/// The answer to our request came first and did not tell the time; the server's copy does.
fn adopt_time(
    db: &Connection,
    conversation: i64,
    message: &IncomingMessage,
) -> Result<bool, StoreError> {
    if !message.outgoing {
        return Ok(false);
    }
    let changed = db
        .prepare_cached(
            "UPDATE messages SET ts_ms = ?1
             WHERE conversation = ?2 AND server_id = ?3 AND outgoing = 1 AND ts_ms <> ?1",
        )?
        .execute(params![message.ts_ms, conversation, message.server_id])?;
    if changed > 0 {
        find_latest(db, conversation)?;
    }
    Ok(changed > 0)
}

/// What was removed only counts if there is nothing else. Both are asked for by themselves, because one order for the two
/// would read the whole conversation.
const LATEST: &str = "UPDATE conversations SET (last_message, last_ts_ms, preview) =
         (SELECT m.id, coalesce(m.ts_ms, 0), iif(m.removed = 0, m.body, '') FROM (SELECT coalesce(
              (SELECT id FROM messages WHERE conversation = ?1 AND removed = 0 ORDER BY ts_ms DESC, id DESC LIMIT 1),
              (SELECT id FROM messages WHERE conversation = ?1 ORDER BY ts_ms DESC, id DESC LIMIT 1)) AS latest)
          LEFT JOIN messages m ON m.id = latest)
     WHERE id = ?1";

/// Looks up which message is the latest, after one of them has moved or gone.
fn find_latest(db: &Connection, conversation: i64) -> Result<(), StoreError> {
    db.prepare_cached(LATEST)?.execute([conversation])?;
    Ok(())
}

/// Joins the server's copy of our message with the row that is waiting for it.
fn confirm(
    db: &Connection,
    conversation: i64,
    message: &IncomingMessage,
) -> Result<bool, StoreError> {
    let Some(client_id) = message.client_id.filter(|_| message.outgoing) else {
        return Ok(false);
    };
    let mut update = db.prepare_cached(
        "UPDATE messages SET server_id = ?1, state = ?2, ts_ms = ?3,
             expires_ms = iif(?6 > 0, ?6, expires_ms)
         WHERE conversation = ?4 AND client_id = ?5 AND outgoing = 1 AND server_id IS NULL RETURNING id",
    )?;
    let sent = state_number(MessageState::Sent);
    let row = update.query_row(
        params![
            message.server_id,
            sent,
            message.ts_ms,
            conversation,
            client_id.cast_signed(),
            expiry(message.ts_ms, message.lifetime_ms),
        ],
        |row| row.get(0),
    );
    let Some(row) = row.optional()? else {
        return Ok(false);
    };
    // Addresses are only known now. Our own quote names the person better than the copy does.
    save_attachment(db, row, message.attachment.as_ref())?;
    Ok(true)
}

fn insert(
    db: &Connection,
    conversation: i64,
    message: &IncomingMessage,
) -> Result<i64, StoreError> {
    db.prepare_cached(
        "INSERT INTO messages (conversation, server_id, client_id, sender_id, sender_name, body, kind,
             ts_ms, outgoing, state, raw, quiet, expires_ms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
    )?
    .execute(params![
        conversation,
        message.server_id,
        message.client_id.map(u64::cast_signed),
        message.sender_id,
        message.sender_name,
        message.body,
        kind_number(message.kind),
        message.ts_ms,
        message.outgoing,
        state_number(MessageState::Sent),
        message.raw,
        !message.live,
        expiry(message.ts_ms, message.lifetime_ms),
    ])?;
    let row = db.last_insert_rowid();
    if message.kind != MessageKind::Unsupported {
        index_text(db, row, &message.body)?;
    }
    save_extras(db, row, message)?;
    Ok(row)
}

fn save_extras(db: &Connection, row: i64, message: &IncomingMessage) -> Result<(), StoreError> {
    save_attachment(db, row, message.attachment.as_ref())?;
    save_quote(db, row, message.quote.as_ref())?;
    receipts::save_mentions(db, row, &message.mentions)?;
    content::save_styles(db, row, &message.styles)
}

pub(crate) fn index_text(db: &Connection, row: i64, body: &str) -> Result<(), StoreError> {
    db.prepare_cached("INSERT INTO messages_text (rowid, body) VALUES (?1, ?2)")?
        .execute(params![row, fold(body)])?;
    Ok(())
}

fn update_summary(
    db: &Connection,
    conversation: i64,
    row: i64,
    message: &IncomingMessage,
) -> Result<(), StoreError> {
    let from_other = !message.outgoing;
    if from_other
        && message.conversation.kind == ConversationKind::Direct
        && !message.sender_name.is_empty()
    {
        db.prepare_cached(
            "UPDATE conversations SET peer_name = ?1 WHERE id = ?2 AND peer_name <> ?1",
        )?
        .execute(params![message.sender_name, conversation])?;
    }
    set_latest(db, conversation, row, message.ts_ms, &message.body)?;
    mark_unread(db, conversation, message)
}

fn mark_unread(
    db: &Connection,
    conversation: i64,
    message: &IncomingMessage,
) -> Result<(), StoreError> {
    if message.live && !message.outgoing {
        db.prepare_cached("UPDATE conversations SET unread = unread + 1 WHERE id = ?1")?
            .execute([conversation])?;
    } else if message.live {
        // We wrote, here or on another device, so what came before has been read.
        mark_seen(db, conversation)?;
    }
    Ok(())
}

/// Makes the message the conversation's latest, unless there is a newer one.
fn set_latest(
    db: &Connection,
    conversation: i64,
    row: i64,
    ts_ms: i64,
    body: &str,
) -> Result<(), StoreError> {
    db.prepare_cached(
        "UPDATE conversations SET last_message = ?1, last_ts_ms = ?2, preview = ?3
             WHERE id = ?4 AND (last_message IS NULL OR last_message = ?1 OR last_ts_ms <= ?2)",
    )?
    .execute(params![row, ts_ms, body, conversation])?;
    Ok(())
}

pub(crate) fn insert_outgoing(
    db: &Connection,
    id: &ConversationId,
    client_id: u64,
    content: &Content,
    ts_ms: i64,
) -> Result<i64, StoreError> {
    let conversation = find_or_create(db, id)?;
    // At the bottom, where it was typed, even if this computer's clock is behind.
    let (last_ts_ms, lifetime_ms): (i64, i64) = db
        .prepare_cached("SELECT last_ts_ms, lifetime_ms FROM conversations WHERE id = ?1")?
        .query_row([conversation], |row| Ok((row.get(0)?, row.get(1)?)))?;
    let ts_ms = ts_ms.max(last_ts_ms);
    db.prepare_cached(
        "INSERT INTO messages (conversation, client_id, sender_id, sender_name, body, kind, ts_ms, outgoing, state, expires_ms)
         VALUES (?1, ?2, '', '', ?3, ?4, ?5, 1, ?6, ?7)",
    )?
    .execute(params![
        conversation,
        client_id.cast_signed(),
        content.body,
        kind_number(content.kind),
        ts_ms,
        state_number(MessageState::Sending),
        expiry(ts_ms, lifetime_ms),
    ])?;
    let row = db.last_insert_rowid();
    index_text(db, row, &content.body)?;
    save_attachment(db, row, content.attachment.as_ref())?;
    save_quote(db, row, content.quote.as_ref())?;
    receipts::save_mentions(db, row, &content.mentions)?;
    content::save_styles(db, row, &content.styles)?;
    set_latest(db, conversation, row, ts_ms, &content.body)?;
    Ok(row)
}

pub(crate) fn set_outgoing_state(
    db: &Connection,
    client_id: u64,
    state: MessageState,
    server_id: Option<&str>,
) -> Result<(), StoreError> {
    let waiting = db
        .prepare_cached(
            "SELECT id, conversation FROM messages WHERE client_id = ?1 AND outgoing = 1 AND server_id IS NULL",
        )?
        .query_row([client_id.cast_signed()], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()?;
    let Some((row, conversation)): Option<(i64, i64)> = waiting else {
        return Ok(());
    };
    let server_id = server_id.filter(|id| !id.is_empty() && *id != "0");
    if let Some(server_id) = server_id
        && has_server_id(db, conversation, server_id)?
    {
        // The server's copy came first and did not name our id, so it got a row of its own.
        db.execute("DELETE FROM messages_text WHERE rowid = ?1", [row])?;
        db.execute("DELETE FROM messages WHERE id = ?1", [row])?;
        return find_latest(db, conversation);
    }
    db.prepare_cached("UPDATE messages SET state = ?1, server_id = ?2 WHERE id = ?3")?
        .execute(params![state_number(state), server_id, row])?;
    Ok(())
}

pub(crate) fn window(
    db: &Connection,
    id: &ConversationId,
    before: Option<(i64, i64)>,
    limit: usize,
) -> Result<Vec<MessageRow>, StoreError> {
    let Some(conversation) = find(db, id)? else {
        return Ok(Vec::new());
    };
    let (ts_ms, row) = before.unwrap_or((i64::MAX, i64::MAX));
    let mut query = db.prepare_cached(
        &(select("messages m")
            + "WHERE m.conversation = ?1 AND (m.ts_ms, m.id) < (?2, ?3)
         ORDER BY m.ts_ms DESC, m.id DESC LIMIT ?4"),
    )?;
    let rows = query.query_map(params![conversation, ts_ms, row, as_limit(limit)], read_row)?;
    let mut rows: Vec<_> = rows.collect::<Result<_, _>>()?;
    rows.reverse();
    add_details(db, conversation, &mut rows)?;
    Ok(rows)
}

fn add_details(
    db: &Connection,
    conversation: i64,
    rows: &mut [MessageRow],
) -> Result<(), StoreError> {
    let seen = receipts::seen_in(db, conversation)?;
    for row in rows {
        if row.outgoing {
            let by = seen.iter().filter(|(_, until_ms)| *until_ms >= row.ts_ms);
            row.seen_by = by.map(|(person, _)| person.clone()).collect();
        }
        row.mentions = receipts::mentions_of(db, row.local_id)?;
        row.styles = content::styles_of(db, row.local_id)?;
        if let Some(server_id) = &row.server_id {
            row.reactions = reactions::of(db, conversation, server_id)?;
        }
    }
    Ok(())
}

/// One message and where it is.
pub(crate) fn one(
    db: &Connection,
    row: i64,
) -> Result<Option<(ConversationId, MessageRow)>, StoreError> {
    let query = select("messages m") + "WHERE m.id = ?1";
    let found = db
        .prepare_cached(&query)?
        .query_row([row], read_row)
        .optional()?;
    let Some(mut message) = found else {
        return Ok(None);
    };
    message.mentions = receipts::mentions_of(db, row)?;
    message.styles = content::styles_of(db, row)?;
    Ok(Some((conversation_of(db, row)?, message)))
}

pub(crate) fn by_server_id(
    db: &Connection,
    id: &ConversationId,
    server_id: &str,
) -> Result<Option<MessageRow>, StoreError> {
    let Some(conversation) = find(db, id)? else {
        return Ok(None);
    };
    let query = select("messages m") + "WHERE m.conversation = ?1 AND m.server_id = ?2";
    let mut query = db.prepare_cached(&query)?;
    let found = query.query_row(params![conversation, server_id], read_row);
    Ok(found.optional()?)
}

/// Where an answer or a pin points to. Either number may be empty.
pub(crate) fn original(
    db: &Connection,
    id: &ConversationId,
    server_id: &str,
    client_id: &str,
) -> Result<Option<i64>, StoreError> {
    let Some(conversation) = find(db, id)? else {
        return Ok(None);
    };
    let mut query = db.prepare_cached(
        "SELECT id FROM messages WHERE conversation = ?1 AND server_id = ?2
         UNION ALL SELECT id FROM messages WHERE conversation = ?1 AND client_id = ?3 LIMIT 1",
    )?;
    let client_id = client_id.parse::<i64>().ok().filter(|id| *id != 0);
    let found = query.query_row(params![conversation, server_id, client_id], |row| {
        row.get(0)
    });
    Ok(found.optional()?)
}

pub(crate) fn latest_incoming(
    db: &Connection,
    id: &ConversationId,
    until: Option<i64>,
) -> Result<Option<MessageRow>, StoreError> {
    let Some(conversation) = find(db, id)? else {
        return Ok(None);
    };
    let query = select("messages m")
        // The service only knows its own numbers.
        + "WHERE m.conversation = ?1 AND m.outgoing = 0 AND m.server_id NOT LIKE 'c%' AND (?2 IS NULL OR m.id <= ?2) ORDER BY m.ts_ms DESC, m.id DESC LIMIT 1";
    let mut query = db.prepare_cached(&query)?;
    let found = query.query_row(params![conversation, until], read_row);
    Ok(found.optional()?)
}

fn conversation_of(db: &Connection, row: i64) -> Result<ConversationId, StoreError> {
    let mut query = db.prepare_cached(
        "SELECT c.kind, c.remote_id FROM messages m JOIN conversations c ON c.id = m.conversation
         WHERE m.id = ?1",
    )?;
    let id = query.query_row([row], |row| {
        Ok(ConversationId {
            kind: crate::conversations::kind_from(row.get(0)?),
            remote_id: row.get(1)?,
        })
    })?;
    Ok(id)
}

pub(crate) fn mark_recalled(db: &Connection, row: i64) -> Result<(), StoreError> {
    db.prepare_cached("UPDATE messages SET recalled = 1 WHERE id = ?1")?
        .execute([row])?;
    Ok(())
}

/// Gives a recording the words that were said in it.
pub(crate) fn set_words(db: &Connection, row: i64, words: &str) -> Result<(), StoreError> {
    let changed = db
        .prepare_cached("UPDATE messages SET body = ?1 WHERE id = ?2")?
        .execute(params![words, row])?;
    if changed > 0 {
        db.execute("DELETE FROM messages_text WHERE rowid = ?1", [row])?;
        index_text(db, row, words)?;
    }
    Ok(())
}

/// Replaces the attachment of a message of ours, once the server has told its addresses.
pub(crate) fn set_attachment(
    db: &Connection,
    row: i64,
    attachment: &Attachment,
) -> Result<(), StoreError> {
    save_attachment(db, row, Some(attachment))
}

/// Removes a message here for good. Returns where it was, or `None` if there is no such message.
/// It stays, marked as removed, until it is wanted back or everything in the conversation is deleted.
pub(crate) fn hide(db: &Connection, row: i64) -> Result<Option<ConversationId>, StoreError> {
    let known: Option<(i64, Option<String>)> = db
        .prepare_cached(
            "SELECT conversation, server_id FROM messages WHERE id = ?1 AND removed = 0",
        )?
        .query_row([row], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()?;
    let Some((conversation, server_id)) = known else {
        return Ok(None);
    };
    let id = conversation_of(db, row)?;
    if let Some(server_id) = server_id {
        db.prepare_cached(
            "INSERT OR IGNORE INTO hidden (conversation, server_id) VALUES (?1, ?2)",
        )?
        .execute(params![conversation, server_id])?;
    }
    db.execute("DELETE FROM messages_text WHERE rowid = ?1", [row])?;
    db.execute("UPDATE messages SET removed = 1 WHERE id = ?1", [row])?;
    find_latest(db, conversation)?;
    Ok(Some(id))
}

/// Takes back that a message was removed here. `None` if it was not, or is gone.
pub(crate) fn bring_back(db: &Connection, row: i64) -> Result<Option<ConversationId>, StoreError> {
    let known: Option<(i64, Option<String>, String, i64)> = db
        .prepare_cached(
            "SELECT conversation, server_id, body, kind FROM messages WHERE id = ?1 AND removed = 1",
        )?
        .query_row([row], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .optional()?;
    let Some((conversation, server_id, body, kind)) = known else {
        return Ok(None);
    };
    db.execute("UPDATE messages SET removed = 0 WHERE id = ?1", [row])?;
    db.execute(
        "DELETE FROM hidden WHERE conversation = ?1 AND server_id = ?2",
        params![conversation, server_id],
    )?;
    if kind_from(kind) != MessageKind::Unsupported {
        index_text(db, row, &body)?;
    }
    find_latest(db, conversation)?;
    Ok(Some(conversation_of(db, row)?))
}

pub(crate) fn search(
    db: &Connection,
    expression: &str,
    within: Option<&ConversationId>,
    limit: usize,
) -> Result<Vec<(ConversationId, MessageRow)>, StoreError> {
    let within = match within {
        Some(id) => match find(db, id)? {
            Some(conversation) => Some(conversation),
            None => return Ok(Vec::new()),
        },
        None => None,
    };
    let mut query = db.prepare_cached(
        &(select("messages_text t JOIN messages m ON m.id = t.rowid")
            + "WHERE messages_text MATCH ?1 AND m.recalled = 0 AND iif(?2 IS NULL, k.hidden = 0, m.conversation = ?2)
               ORDER BY m.ts_ms DESC, m.id DESC LIMIT ?3"),
    )?;
    let rows = query.query_map(params![expression, within, as_limit(limit)], read_row)?;
    let rows: Vec<MessageRow> = rows.collect::<Result<_, _>>()?;
    rows.into_iter()
        .map(|row| Ok((conversation_of(db, row.local_id)?, row)))
        .collect()
}

/// What people have sent to each other, apart from words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shared {
    /// With videos.
    Pictures,
    Files,
    /// Pages, and texts with an address in them.
    Links,
}

pub(crate) fn shared(
    db: &Connection,
    id: &ConversationId,
    what: Shared,
    limit: usize,
) -> Result<Vec<MessageRow>, StoreError> {
    let Some(conversation) = find(db, id)? else {
        return Ok(Vec::new());
    };
    let kinds: &[MessageKind] = match what {
        Shared::Pictures => &[MessageKind::Photo, MessageKind::Video, MessageKind::Gif],
        Shared::Files => &[MessageKind::File],
        Shared::Links => &[MessageKind::Link],
    };
    let kinds = kinds
        .iter()
        .map(|kind| content::kind_number(*kind).to_string());
    let kinds = kinds.collect::<Vec<_>>().join(", ");
    let or_text = if what == Shared::Links {
        let text = content::kind_number(MessageKind::Text);
        format!("OR (m.kind = {text} AND (m.body LIKE '%http://%' OR m.body LIKE '%https://%'))")
    } else {
        String::new()
    };
    let query = select("messages m")
        + &format!(
            "WHERE m.conversation = ?1 AND m.recalled = 0 AND m.removed = 0 AND (m.kind IN ({kinds}) {or_text})
             ORDER BY m.ts_ms DESC, m.id DESC LIMIT ?2"
        );
    let mut query = db.prepare_cached(&query)?;
    let rows = query.query_map(params![conversation, as_limit(limit)], read_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(crate) fn window_around(
    db: &Connection,
    id: &ConversationId,
    row: i64,
    limit: usize,
) -> Result<Vec<MessageRow>, StoreError> {
    let ts_ms: Option<i64> = db
        .prepare_cached("SELECT ts_ms FROM messages WHERE id = ?1")?
        .query_row([row], |row| row.get(0))
        .optional()?;
    let Some(ts_ms) = ts_ms else {
        return Ok(Vec::new());
    };
    let mut rows = window(db, id, Some((ts_ms, row)), limit / 2)?;
    rows.extend(window_after(db, id, (ts_ms, row - 1), limit - limit / 2)?);
    Ok(rows)
}

pub(crate) fn raw(db: &Connection, row: i64) -> Result<Option<String>, StoreError> {
    let mut query = db.prepare_cached("SELECT raw FROM messages WHERE id = ?1")?;
    Ok(query
        .query_row([row], |row| row.get(0))
        .optional()?
        .flatten())
}

fn read_row(row: &Row<'_>) -> rusqlite::Result<MessageRow> {
    let kind = kind_from(row.get(6)?);
    let sender_name: String = row.get(4)?;
    Ok(MessageRow {
        local_id: row.get(0)?,
        server_id: row.get(1)?,
        client_id: row.get::<_, Option<i64>>(2)?.map(i64::cast_unsigned),
        sender_id: row.get(3)?,
        body: without_gaps(row.get(5)?, kind, &sender_name),
        sender_name,
        kind,
        attachment: content::read_attachment(row, 15)?,
        quote: content::read_quote(row, 15)?,
        reactions: Vec::new(),
        ts_ms: row.get(7)?,
        outgoing: row.get(8)?,
        state: match row.get::<_, i64>(9)? {
            0 => MessageState::Sending,
            1 => MessageState::Sent,
            2 => MessageState::Failed,
            _ => MessageState::Uncertain,
        },
        recalled: row.get(10)?,
        sender_avatar: row.get(11)?,
        reached: match row.get::<_, i64>(12)? {
            0 => Reached::Server,
            1 => Reached::Device,
            _ => Reached::Eyes,
        },
        expires_ms: row.get(13)?,
        removed: row.get(14)?,
        seen_by: Vec::new(),
        mentions: Vec::new(),
        styles: Vec::new(),
    })
}

fn as_limit(limit: usize) -> i64 {
    i64::try_from(limit).unwrap_or(i64::MAX)
}

pub(crate) fn window_after(
    db: &Connection,
    id: &ConversationId,
    after: (i64, i64),
    limit: usize,
) -> Result<Vec<MessageRow>, StoreError> {
    let Some(conversation) = find(db, id)? else {
        return Ok(Vec::new());
    };
    let mut query = db.prepare_cached(
        &(select("messages m")
            + "WHERE m.conversation = ?1 AND (m.ts_ms, m.id) > (?2, ?3)
         ORDER BY m.ts_ms, m.id LIMIT ?4"),
    )?;
    let rows = query.query_map(
        params![conversation, after.0, after.1, as_limit(limit)],
        read_row,
    )?;
    let mut rows: Vec<_> = rows.collect::<Result<_, _>>()?;
    add_details(db, conversation, &mut rows)?;
    Ok(rows)
}

pub(crate) fn retry(
    db: &Connection,
    row: i64,
    client_id: u64,
) -> Result<Option<(ConversationId, Content)>, StoreError> {
    let changed = db
        .prepare_cached(
            "UPDATE messages SET client_id = ?1, state = ?2
             WHERE id = ?3 AND outgoing = 1 AND server_id IS NULL AND state IN (?4, ?5)",
        )?
        .execute(params![
            client_id.cast_signed(),
            state_number(MessageState::Sending),
            row,
            state_number(MessageState::Failed),
            state_number(MessageState::Uncertain),
        ])?;
    if changed == 0 {
        return Ok(None);
    }
    let found = one(db, row)?;
    Ok(found.map(|(id, message)| {
        let content = Content {
            kind: message.kind,
            body: message.body,
            attachment: message.attachment,
            quote: message.quote,
            mentions: message.mentions,
            styles: message.styles,
        };
        (id, content)
    }))
}

pub(crate) fn interrupt_sends(db: &Connection, in_flight: &[u64]) -> Result<(), StoreError> {
    let [uncertain, failed, sending] = [
        MessageState::Uncertain,
        MessageState::Failed,
        MessageState::Sending,
    ]
    .map(state_number);
    for client_id in in_flight {
        db.execute(
            "UPDATE messages SET state = ?1 WHERE client_id = ?2 AND server_id IS NULL AND state = ?3",
            params![uncertain, client_id.cast_signed(), sending],
        )?;
    }
    db.execute(
        "UPDATE messages SET state = ?1 WHERE server_id IS NULL AND state = ?2",
        [failed, sending],
    )?;
    Ok(())
}

/// For when nobody knows any more how far sending had come.
pub(crate) fn doubt_sends(db: &Connection) -> Result<(), StoreError> {
    db.execute(
        "UPDATE messages SET state = ?1 WHERE server_id IS NULL AND state = ?2",
        [
            state_number(MessageState::Uncertain),
            state_number(MessageState::Sending),
        ],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{LATEST, UNREADABLE};
    use crate::schema::bring_up_to_date;
    use rusqlite::Connection;

    /// Both are asked with nearly every message, so they must not take longer the more there are.
    #[test]
    fn a_new_message_does_not_read_the_whole_conversation() {
        let db = Connection::open_in_memory().unwrap();
        bring_up_to_date(&db, 0).unwrap();
        let plan = |sql: &str| {
            let mut query = db.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
            let steps = query.raw_query().mapped(|row| row.get::<_, String>(3));
            steps.collect::<Result<Vec<_>, _>>().unwrap().join("\n")
        };
        let unreadable = plan(UNREADABLE);
        assert!(unreadable.contains("client_id=?"), "{unreadable}");
        let latest = plan(LATEST);
        assert!(!latest.contains("TEMP B-TREE"), "{latest}");
    }
}
