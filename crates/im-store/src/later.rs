use im_model::{Content, ConversationId, Later, Mention, Style};
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::StoreError;
use crate::conversations::{find, find_or_create, kind_from};

const SELECT: &str = "SELECT l.id, k.kind, k.remote_id, l.due_ms, l.body, l.missed, l.looks
     FROM later l JOIN conversations k ON k.id = l.conversation";

pub(crate) fn add(
    db: &Connection,
    to: &ConversationId,
    due_ms: i64,
    content: &Content,
) -> Result<(), StoreError> {
    let conversation = find_or_create(db, to)?;
    db.execute(
        "INSERT INTO later (conversation, due_ms, body, looks) VALUES (?1, ?2, ?3, ?4)",
        params![conversation, due_ms, content.body, write_looks(content)],
    )?;
    Ok(())
}

pub(crate) fn of(db: &Connection, to: &ConversationId) -> Result<Vec<Later>, StoreError> {
    let Some(conversation) = find(db, to)? else {
        return Ok(Vec::new());
    };
    let query = format!("{SELECT} WHERE l.conversation = ?1 ORDER BY l.due_ms, l.id");
    let mut query = db.prepare_cached(&query)?;
    let rows = query.query_map([conversation], read)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Those that wait for their time, the next one first.
pub(crate) fn waiting(db: &Connection) -> Result<Vec<Later>, StoreError> {
    let query = format!("{SELECT} WHERE l.missed = 0 ORDER BY l.due_ms, l.id");
    let mut query = db.prepare_cached(&query)?;
    let rows = query.query_map([], read)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Takes it out. `None` if it is gone already, so that nobody sends it twice.
pub(crate) fn take(db: &Connection, id: i64) -> Result<Option<Later>, StoreError> {
    let query = format!("{SELECT} WHERE l.id = ?1");
    let found = db.query_row(&query, [id], read).optional()?;
    let removed = db.execute("DELETE FROM later WHERE id = ?1", [id])?;
    Ok(found.filter(|_| removed > 0))
}

pub(crate) fn miss(db: &Connection, id: i64) -> Result<(), StoreError> {
    db.execute("UPDATE later SET missed = 1 WHERE id = ?1", [id])?;
    Ok(())
}

fn read(row: &Row<'_>) -> rusqlite::Result<Later> {
    let (mentions, styles) = read_looks(&row.get::<_, String>(6)?);
    Ok(Later {
        id: row.get(0)?,
        to: ConversationId {
            kind: kind_from(row.get(1)?),
            remote_id: row.get(2)?,
        },
        due_ms: row.get(3)?,
        content: Content {
            body: row.get(4)?,
            mentions,
            styles,
            ..Content::default()
        },
        missed: row.get(5)?,
    })
}

/// A line for each: what it is, where it begins, how long it is, and whom or how.
fn write_looks(content: &Content) -> String {
    let mentions = content.mentions.iter();
    let mentions = mentions.map(|m| format!("who\t{}\t{}\t{}\n", m.start, m.length, m.user_id));
    let styles = content.styles.iter();
    let styles = styles.map(|s| format!("how\t{}\t{}\t{}\n", s.start, s.length, s.look));
    mentions.chain(styles).collect()
}

fn read_looks(looks: &str) -> (Vec<Mention>, Vec<Style>) {
    let (mut mentions, mut styles) = (Vec::new(), Vec::new());
    for line in looks.lines() {
        let mut parts = line.splitn(4, '\t');
        let (what, start) = (parts.next(), parts.next());
        let (Some(start), Some(length), Some(rest)) = (
            start.and_then(|n| n.parse().ok()),
            parts.next().and_then(|n| n.parse().ok()),
            parts.next(),
        ) else {
            continue;
        };
        match what {
            Some("who") => mentions.push(Mention {
                user_id: rest.into(),
                start,
                length,
            }),
            _ => styles.push(Style {
                start,
                length,
                look: rest.into(),
            }),
        }
    }
    (mentions, styles)
}
