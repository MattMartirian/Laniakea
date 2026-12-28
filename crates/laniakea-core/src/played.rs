//! What is remembered about a video or a song besides the file itself. It goes with the file when it changes library or zone.

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::Result;

/// What the player knows about a video or a song.
#[derive(Debug, Default)]
pub(crate) struct Played {
    duration: Option<i64>,
    marks: Vec<(i64, String)>,
    resume: Option<i64>,
    eq: Option<String>,
}

impl Played {
    pub(crate) fn read(conn: &Connection, id: &str) -> Result<Played> {
        let mut marks = conn.prepare("SELECT at_ms, name FROM marks WHERE item_id = ?1 ORDER BY id")?;
        Ok(Played {
            duration: conn.query_row("SELECT duration FROM items WHERE id = ?1", [id], |r| r.get(0))?,
            marks: marks.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?,
            resume: conn.query_row("SELECT at_ms FROM resume WHERE item_id = ?1", [id], |r| r.get(0)).optional()?,
            eq: conn.query_row("SELECT settings FROM eq WHERE item_id = ?1", [id], |r| r.get(0)).optional()?,
        })
    }

    /// Only adds: an item that got its lost file back keeps what it had.
    pub(crate) fn write(&self, conn: &Connection, id: &str) -> Result<()> {
        conn.execute("UPDATE items SET duration = COALESCE(duration, ?1) WHERE id = ?2", params![self.duration, id])?;
        for (at, name) in &self.marks {
            let sql = "INSERT INTO marks (item_id, at_ms, name) SELECT ?1, ?2, ?3 WHERE NOT EXISTS (SELECT 1 FROM marks WHERE item_id = ?1 AND at_ms = ?2)";
            conn.execute(sql, params![id, at, name])?;
        }
        if let Some(at) = self.resume {
            conn.execute("INSERT OR IGNORE INTO resume (item_id, at_ms) VALUES (?1, ?2)", params![id, at])?;
        }
        if let Some(settings) = &self.eq {
            conn.execute("INSERT OR IGNORE INTO eq (item_id, settings) VALUES (?1, ?2)", params![id, settings])?;
        }
        Ok(())
    }
}
