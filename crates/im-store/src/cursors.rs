use rusqlite::{Connection, params};

use crate::{Cursor, StoreError};

pub(crate) fn save(db: &Connection, cursor: &Cursor) -> Result<(), StoreError> {
    db.prepare_cached(
        "INSERT INTO cursors (cmd, sub, last_id, history) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT DO UPDATE SET last_id = excluded.last_id, history = excluded.history",
    )?
    .execute(params![
        cursor.cmd,
        cursor.sub,
        cursor.last_id,
        cursor.history
    ])?;
    Ok(())
}

pub(crate) fn list(db: &Connection) -> Result<Vec<Cursor>, StoreError> {
    let mut query =
        db.prepare_cached("SELECT cmd, sub, last_id, history FROM cursors ORDER BY cmd, sub")?;
    let rows = query.query_map([], |row| {
        Ok(Cursor {
            cmd: row.get(0)?,
            sub: row.get(1)?,
            last_id: row.get(2)?,
            history: row.get(3)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}
