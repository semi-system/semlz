use im_model::{
    Aside, Contact, ConversationId, ConversationKind, ConversationSummary, Hidden, Label,
};
use rusqlite::{Connection, OptionalExtension, params};

use crate::fold::fold;
use crate::{StoreError, messages};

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

pub(crate) fn upsert_people(db: &Connection, people: &[Contact]) -> Result<(), StoreError> {
    let mut update = db.prepare_cached(
        "INSERT INTO conversations (kind, remote_id, title, avatar) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT DO UPDATE SET title = excluded.title, avatar = excluded.avatar, listed = 1
         WHERE title <> excluded.title OR avatar <> excluded.avatar OR listed = 0",
    )?;
    for person in people {
        let kind = kind_number(person.id.kind);
        update.execute(params![
            kind,
            person.id.remote_id,
            person.name,
            person.avatar
        ])?;
    }
    Ok(())
}

/// Names those who have none here yet. Whether they are friends, only the server can say.
pub(crate) fn name_unknown(db: &Connection, people: &[Contact]) -> Result<(), StoreError> {
    let mut update = db.prepare_cached(
        "INSERT INTO conversations (kind, remote_id, title, avatar, listed) VALUES (?1, ?2, ?3, ?4, 0)
         ON CONFLICT DO UPDATE SET title = excluded.title, listed = 0,
             avatar = iif(avatar = '', excluded.avatar, avatar)
         WHERE title = ''",
    )?;
    for person in people {
        let kind = kind_number(person.id.kind);
        update.execute(params![
            kind,
            person.id.remote_id,
            person.name,
            person.avatar
        ])?;
    }
    Ok(())
}

pub(crate) fn name_of(db: &Connection, person: &str) -> Result<Option<String>, StoreError> {
    let mut query = db.prepare_cached(
        "SELECT iif(title <> '', title, peer_name) name FROM conversations WHERE kind = ?1 AND remote_id = ?2 AND name <> ''",
    )?;
    let of_theirs = params![kind_number(ConversationKind::Direct), person];
    let known = query.query_row(of_theirs, |row| row.get(0)).optional()?;
    if known.is_some() {
        return Ok(known);
    }
    // Among the latest messages, because all of them would take long.
    let mut query = db.prepare_cached(
        "SELECT sender_name FROM (SELECT sender_id, sender_name FROM messages ORDER BY id DESC LIMIT 5000)
         WHERE sender_id = ?1 AND sender_name <> '' LIMIT 1",
    )?;
    Ok(query.query_row([person], |row| row.get(0)).optional()?)
}

/// Those who wrote with us but are no friends, the latest first. No list tells how they look.
pub(crate) fn strangers(db: &Connection) -> Result<Vec<String>, StoreError> {
    let mut query = db.prepare_cached(
        "SELECT remote_id FROM conversations
         WHERE kind = ?1 AND last_message IS NOT NULL AND NOT (title <> '' AND listed = 1)
         ORDER BY last_ts_ms DESC LIMIT 200",
    )?;
    let ids = query.query_map([kind_number(ConversationKind::Direct)], |row| row.get(0))?;
    Ok(ids.collect::<Result<_, _>>()?)
}

/// How people look who are no friends, and what they call themselves until a message of theirs says it. What the list of
/// friends says is not touched.
pub(crate) fn show_faces(db: &Connection, people: &[Contact]) -> Result<(), StoreError> {
    let mut update = db.prepare_cached(
        "INSERT INTO conversations (kind, remote_id, title, avatar, listed) VALUES (?1, ?2, ?3, ?4, 0)
         ON CONFLICT DO UPDATE SET avatar = iif(excluded.avatar = '', avatar, excluded.avatar),
             peer_name = iif(peer_name = '', excluded.title, peer_name)
         WHERE NOT (title <> '' AND listed = 1)",
    )?;
    for person in people {
        update.execute(params![
            kind_number(person.id.kind),
            person.id.remote_id,
            person.name,
            person.avatar
        ])?;
    }
    Ok(())
}

/// Under which our own picture is kept. Nobody has this id, and without a title it is no contact.
pub(crate) const OURSELVES: &str = "me";

pub(crate) fn set_own_avatar(db: &Connection, avatar: &str) -> Result<(), StoreError> {
    db.execute(
        "INSERT INTO conversations (kind, remote_id, avatar) VALUES (?1, ?2, ?3)
         ON CONFLICT DO UPDATE SET avatar = excluded.avatar",
        params![kind_number(ConversationKind::Direct), OURSELVES, avatar],
    )?;
    Ok(())
}

/// Empty if it is not known.
pub(crate) fn own_avatar(db: &Connection) -> Result<String, StoreError> {
    let mut query =
        db.prepare("SELECT avatar FROM conversations WHERE kind = ?1 AND remote_id = ?2")?;
    let found = query.query_row(
        params![kind_number(ConversationKind::Direct), OURSELVES],
        |row| row.get(0),
    );
    Ok(found.optional()?.unwrap_or_default())
}

/// These and no others are friends, or groups we are in.
pub(crate) fn set_listed(
    db: &Connection,
    kind: ConversationKind,
    people: &[Contact],
) -> Result<(), StoreError> {
    db.execute(
        "UPDATE conversations SET listed = 0 WHERE kind = ?1 AND title <> '' AND listed = 1",
        [kind_number(kind)],
    )?;
    upsert_people(db, people)
}

pub(crate) fn mark_read(
    db: &Connection,
    id: &ConversationId,
    until: Option<i64>,
) -> Result<(), StoreError> {
    match (find(db, id)?, until) {
        (None, _) => Ok(()),
        (Some(conversation), None) => messages::mark_seen(db, conversation),
        (Some(conversation), Some(row)) => messages::mark_seen_until(db, conversation, row),
    }
}

pub(crate) fn list(db: &Connection) -> Result<Vec<ConversationSummary>, StoreError> {
    let mut query = db.prepare_cached(
        // Friends under the names that were given to them here.
        "SELECT c.kind, c.remote_id, iif(c.title <> '', c.title, c.peer_name), c.preview, c.last_ts_ms,
                c.unread, m.outgoing, iif(f.title <> '', f.title, m.sender_name), m.recalled, iif(m.removed, 0, m.kind), c.avatar, c.pinned, c.muted_until_ms, c.label, c.marked,
                c.hidden, c.lifetime_ms, c.aside
         FROM conversations c JOIN messages m ON m.id = c.last_message
         LEFT JOIN conversations f ON f.kind = ?1 AND f.remote_id = m.sender_id AND f.listed = 1
         ORDER BY c.pinned = 0, c.pinned, c.last_ts_ms DESC, c.id DESC",
    )?;
    let rows = query.query_map([kind_number(ConversationKind::Direct)], |row| {
        let kind = kind_from(row.get(0)?);
        let preview_kind = crate::content::kind_from(row.get(9)?);
        let preview_sender: String = row.get(7)?;
        Ok(ConversationSummary {
            id: ConversationId {
                kind,
                remote_id: row.get(1)?,
            },
            title: row.get(2)?,
            preview: messages::without_gaps(row.get(3)?, preview_kind, &preview_sender),
            last_ts_ms: row.get(4)?,
            unread: row.get(5)?,
            preview_outgoing: row.get(6)?,
            preview_sender,
            preview_recalled: row.get(8)?,
            preview_kind,
            avatar: row.get(10)?,
            pinned: row.get::<_, i64>(11)? > 0,
            muted_until_ms: row.get(12)?,
            label: row.get(13)?,
            marked: row.get(14)?,
            hidden: row.get(15)?,
            lifetime_ms: row.get(16)?,
            aside: row.get(17)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// These and no others, the first one on top.
pub(crate) fn set_pinned(db: &Connection, pinned: &[ConversationId]) -> Result<(), StoreError> {
    db.execute("UPDATE conversations SET pinned = 0 WHERE pinned <> 0", [])?;
    for (place, id) in (1_i64..).zip(pinned) {
        let row = find_or_create(db, id)?;
        db.prepare_cached("UPDATE conversations SET pinned = ?1 WHERE id = ?2")?
            .execute([place, row])?;
    }
    Ok(())
}

/// These and no others.
pub(crate) fn set_marked(db: &Connection, marked: &[ConversationId]) -> Result<(), StoreError> {
    db.execute("UPDATE conversations SET marked = 0 WHERE marked = 1", [])?;
    for id in marked {
        let row = find_or_create(db, id)?;
        db.prepare_cached("UPDATE conversations SET marked = 1 WHERE id = ?1")?
            .execute([row])?;
    }
    Ok(())
}

/// These and no others, or none as long as there is only one box.
pub(crate) fn set_aside(db: &Connection, aside: &Aside) -> Result<(), StoreError> {
    db.execute("UPDATE conversations SET aside = 0 WHERE aside = 1", [])?;
    for id in aside.conversations.iter().filter(|_| aside.on) {
        let row = find_or_create(db, id)?;
        db.prepare_cached("UPDATE conversations SET aside = 1 WHERE id = ?1")?
            .execute([row])?;
    }
    db.execute(
        "INSERT INTO kept (name, value) VALUES ('two boxes', ?1)
         ON CONFLICT DO UPDATE SET value = excluded.value",
        [i32::from(aside.on).to_string()],
    )?;
    Ok(())
}

pub(crate) fn has_two_boxes(db: &Connection) -> Result<bool, StoreError> {
    let mut query = db.prepare_cached("SELECT value = '1' FROM kept WHERE name = 'two boxes'")?;
    Ok(query
        .query_row([], |row| row.get(0))
        .optional()?
        .unwrap_or(false))
}

/// These and no others.
pub(crate) fn set_hidden(db: &Connection, hidden: &Hidden) -> Result<(), StoreError> {
    db.execute("UPDATE conversations SET hidden = 0 WHERE hidden = 1", [])?;
    for id in &hidden.conversations {
        let row = find_or_create(db, id)?;
        db.prepare_cached("UPDATE conversations SET hidden = 1 WHERE id = ?1")?
            .execute([row])?;
    }
    db.execute("DELETE FROM hidden_pin", [])?;
    if !hidden.pin.is_empty() {
        db.execute("INSERT INTO hidden_pin (pin) VALUES (?1)", [&hidden.pin])?;
    }
    Ok(())
}

pub(crate) fn hidden_pin(db: &Connection) -> Result<String, StoreError> {
    let pin = db.query_row("SELECT pin FROM hidden_pin", [], |row| row.get(0));
    Ok(pin.optional()?.unwrap_or_default())
}

/// In these and no others. Messages that are here already stay as long as they were meant to.
pub(crate) fn set_lifetimes(
    db: &Connection,
    lifetimes: &[(ConversationId, i64)],
) -> Result<(), StoreError> {
    db.execute(
        "UPDATE conversations SET lifetime_ms = 0 WHERE lifetime_ms <> 0",
        [],
    )?;
    for (id, lifetime_ms) in lifetimes {
        let row = find_or_create(db, id)?;
        db.prepare_cached("UPDATE conversations SET lifetime_ms = ?1 WHERE id = ?2")?
            .execute([*lifetime_ms, row])?;
    }
    Ok(())
}

pub(crate) fn set_muted(
    db: &Connection,
    muted: &[(ConversationId, i64)],
) -> Result<(), StoreError> {
    db.execute(
        "UPDATE conversations SET muted_until_ms = 0 WHERE muted_until_ms <> 0",
        [],
    )?;
    for (id, until) in muted {
        let row = find_or_create(db, id)?;
        db.prepare_cached("UPDATE conversations SET muted_until_ms = ?1 WHERE id = ?2")?
            .execute([*until, row])?;
    }
    Ok(())
}

pub(crate) fn set_labels(
    db: &Connection,
    labels: &[(Label, Vec<ConversationId>)],
) -> Result<(), StoreError> {
    db.execute("DELETE FROM labels", [])?;
    db.execute(
        "UPDATE conversations SET label = NULL WHERE label IS NOT NULL",
        [],
    )?;
    for (place, (label, conversations)) in (0_i64..).zip(labels) {
        db.prepare_cached(
            "INSERT OR REPLACE INTO labels (id, place, name, color) VALUES (?1, ?2, ?3, ?4)",
        )?
        .execute(params![label.id, place, label.name, label.color])?;
        for id in conversations {
            let row = find_or_create(db, id)?;
            db.prepare_cached("UPDATE conversations SET label = ?1 WHERE id = ?2")?
                .execute([label.id, row])?;
        }
    }
    Ok(())
}

pub(crate) fn labels(db: &Connection) -> Result<Vec<Label>, StoreError> {
    let mut query = db.prepare_cached("SELECT id, name, color FROM labels ORDER BY place")?;
    let rows = query.query_map([], |row| {
        Ok(Label {
            id: row.get(0)?,
            name: row.get(1)?,
            color: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(crate) fn contacts(db: &Connection) -> Result<Vec<Contact>, StoreError> {
    let mut query = db.prepare_cached(
        "SELECT kind, remote_id, title, avatar FROM conversations WHERE title <> '' AND listed = 1",
    )?;
    let rows = query.query_map([], |row| {
        Ok(Contact {
            id: ConversationId {
                kind: kind_from(row.get(0)?),
                remote_id: row.get(1)?,
            },
            name: row.get(2)?,
            avatar: row.get(3)?,
        })
    })?;
    let mut contacts: Vec<_> = rows.collect::<Result<_, _>>()?;
    contacts.sort_by_cached_key(|contact| {
        let name = fold(&contact.name);
        let last = name
            .split_whitespace()
            .last()
            .unwrap_or_default()
            .to_owned();
        (last, name)
    });
    Ok(contacts)
}
