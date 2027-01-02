//! What a message says besides its text, in tables of its own because most messages have none.

use im_model::{Attachment, Content, MessageKind, Quote, StickerId, Style};
use rusqlite::{Connection, Row, params};

use crate::StoreError;

/// To be joined as `a` and `q`; read by [`read_attachment`] and [`read_quote`].
pub(crate) const COLUMNS: &str = "a.url, a.thumb, a.name, a.size, a.width, a.height, a.duration_ms,
    a.album, a.album_place, a.album_count, a.sticker, a.sticker_category, a.sticker_style,
    q.server_id, q.client_id, q.sender_id, q.sender_name, q.text, q.kind, a.checksum";
pub(crate) const JOINS: &str =
    "LEFT JOIN attachments a ON a.message = m.id LEFT JOIN quotes q ON q.message = m.id";

const KINDS: [MessageKind; 17] = [
    MessageKind::Text,
    MessageKind::Unsupported,
    MessageKind::Photo,
    MessageKind::Sticker,
    MessageKind::File,
    MessageKind::Voice,
    MessageKind::Video,
    MessageKind::Gif,
    MessageKind::Link,
    MessageKind::Notice,
    MessageKind::Contact,
    MessageKind::Location,
    MessageKind::Reminder,
    MessageKind::BankCard,
    MessageKind::Drawn,
    MessageKind::Poll,
    MessageKind::Call,
];

/// The numbers are stored, so entries of `KINDS` never move.
pub(crate) fn kind_number(kind: MessageKind) -> i64 {
    let place = KINDS.iter().position(|other| *other == kind);
    place.map_or(1, |place| place as i64)
}

pub(crate) fn kind_from(number: i64) -> MessageKind {
    let place = usize::try_from(number).ok();
    let kind = place.and_then(|place| KINDS.get(place));
    kind.copied().unwrap_or(MessageKind::Unsupported)
}

/// Replaces the message's attachment, if there is a new one.
pub(crate) fn save_attachment(
    db: &Connection,
    message: i64,
    attachment: Option<&Attachment>,
) -> Result<(), StoreError> {
    let Some(a) = attachment else { return Ok(()) };
    db.prepare_cached(
        "INSERT OR REPLACE INTO attachments (message, url, thumb, name, size, width, height, duration_ms,
             album, album_place, album_count, sticker, sticker_category, sticker_style, checksum)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
    )?
    .execute(params![
        message,
        a.url,
        a.thumb,
        a.name,
        i64::try_from(a.size).unwrap_or(i64::MAX),
        a.width,
        a.height,
        a.duration_ms,
        a.album,
        a.album_place,
        a.album_count,
        a.sticker.map(|s| s.id),
        a.sticker.map(|s| s.category),
        a.sticker.map(|s| s.style),
        a.checksum,
    ])?;
    Ok(())
}

pub(crate) fn save_quote(
    db: &Connection,
    message: i64,
    quote: Option<&Quote>,
) -> Result<(), StoreError> {
    let Some(q) = quote else { return Ok(()) };
    db.prepare_cached(
        "INSERT OR REPLACE INTO quotes (message, server_id, client_id, sender_id, sender_name, text, kind)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?
    .execute(params![
        message,
        q.server_id,
        q.client_id,
        q.sender_id,
        q.sender_name,
        q.text,
        kind_number(q.kind)
    ])?;
    Ok(())
}

pub(crate) fn save_styles(
    db: &Connection,
    message: i64,
    styles: &[Style],
) -> Result<(), StoreError> {
    for style in styles {
        db.prepare_cached(
            "INSERT OR IGNORE INTO styles (message, start, length, look) VALUES (?1, ?2, ?3, ?4)",
        )?
        .execute(params![message, style.start, style.length, style.look])?;
    }
    Ok(())
}

pub(crate) fn styles_of(db: &Connection, message: i64) -> Result<Vec<Style>, StoreError> {
    let mut query = db.prepare_cached(
        "SELECT start, length, look FROM styles WHERE message = ?1 ORDER BY start, length",
    )?;
    let rows = query.query_map([message], |row| {
        Ok(Style {
            start: row.get(0)?,
            length: row.get(1)?,
            look: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// `at` is the place of the first of `COLUMNS` in the row.
pub(crate) fn read_attachment(row: &Row<'_>, at: usize) -> rusqlite::Result<Option<Attachment>> {
    let Some(url) = row.get(at)? else {
        return Ok(None);
    };
    let sticker = match row.get(at + 10)? {
        Some(id) => Some(StickerId {
            id,
            category: row.get(at + 11)?,
            style: row.get(at + 12)?,
        }),
        None => None,
    };
    Ok(Some(Attachment {
        url,
        thumb: row.get(at + 1)?,
        name: row.get(at + 2)?,
        size: row.get::<_, i64>(at + 3)?.max(0).unsigned_abs(),
        width: row.get(at + 4)?,
        height: row.get(at + 5)?,
        duration_ms: row.get(at + 6)?,
        album: row.get(at + 7)?,
        album_place: row.get(at + 8)?,
        album_count: row.get(at + 9)?,
        sticker,
        checksum: row.get(at + 19)?,
    }))
}

pub(crate) fn read_quote(row: &Row<'_>, at: usize) -> rusqlite::Result<Option<Quote>> {
    let Some(server_id) = row.get(at + 13)? else {
        return Ok(None);
    };
    Ok(Some(Quote {
        server_id,
        client_id: row.get(at + 14)?,
        sender_id: row.get(at + 15)?,
        sender_name: row.get(at + 16)?,
        text: row.get(at + 17)?,
        kind: kind_from(row.get(at + 18)?),
    }))
}

const READER: &str = "reader";

/// Gives messages that could not be shown another chance, and mends what earlier readers got wrong. Whether any of them
/// changed.
pub(crate) fn reparse(
    db: &Connection,
    reader: u32,
    parse: impl Fn(&str) -> Option<Content>,
) -> Result<bool, StoreError> {
    let mut known = db.prepare_cached("SELECT value FROM facts WHERE name = ?1 AND value >= ?2")?;
    if known.exists(params![READER, reader])? {
        return Ok(false);
    }
    let mut waiting =
        db.prepare_cached("SELECT id, raw FROM messages WHERE kind = ?1 AND raw IS NOT NULL")?;
    let rows = waiting.query_map([kind_number(MessageKind::Unsupported)], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    })?;
    let found: Vec<_> = rows
        .filter_map(|row| row.map(|(id, raw)| Some((id, parse(&raw)?))).transpose())
        .collect::<Result<_, _>>()?;
    for (row, content) in &found {
        db.prepare_cached("UPDATE messages SET kind = ?1, body = ?2, raw = NULL WHERE id = ?3")?
            .execute(params![kind_number(content.kind), content.body, row])?;
        save_attachment(db, *row, content.attachment.as_ref())?;
        save_quote(db, *row, content.quote.as_ref())?;
        crate::receipts::save_mentions(db, *row, &content.mentions)?;
        save_styles(db, *row, &content.styles)?;
        crate::messages::index_text(db, *row, &content.body)?;
        db.prepare_cached("UPDATE conversations SET preview = ?1 WHERE last_message = ?2")?
            .execute(params![content.body, row])?;
    }
    // Earlier readers took what applications write by mistake for the caption of a picture.
    let mut wrong = db.prepare_cached(
        "SELECT id FROM messages WHERE kind = ?1
         AND (body GLOB 'content://*' OR body GLOB 'file://*' OR body GLOB '/storage/*' OR body = '[Hình ảnh]')",
    )?;
    let wrong = wrong.query_map([kind_number(MessageKind::Photo)], |row| row.get(0))?;
    let wrong: Vec<i64> = wrong.collect::<Result<_, _>>()?;
    for row in &wrong {
        db.prepare_cached("UPDATE messages SET body = '' WHERE id = ?1")?
            .execute([row])?;
        crate::messages::index_text(db, *row, "")?;
        db.prepare_cached("UPDATE conversations SET preview = '' WHERE last_message = ?1")?
            .execute([row])?;
    }
    db.prepare_cached("INSERT OR REPLACE INTO facts (name, value) VALUES (?1, ?2)")?
        .execute(params![READER, reader])?;
    Ok(!found.is_empty() || !wrong.is_empty())
}

pub(crate) fn recent_stickers(db: &Connection, limit: usize) -> Result<Vec<StickerId>, StoreError> {
    let mut query = db.prepare_cached(
        "SELECT a.sticker, a.sticker_category, a.sticker_style FROM attachments a
         JOIN messages m ON m.id = a.message
         WHERE a.sticker IS NOT NULL AND m.outgoing = 1
         GROUP BY a.sticker ORDER BY max(m.ts_ms) DESC LIMIT ?1",
    )?;
    let rows = query.query_map([i64::try_from(limit).unwrap_or(i64::MAX)], |row| {
        Ok(StickerId {
            id: row.get(0)?,
            category: row.get(1)?,
            style: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}
