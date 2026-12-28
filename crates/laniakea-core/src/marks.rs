//! Marks in a video: moments the user flagged ("something happened here"), each with a name of their own.
//! They are stored in the index of the zone that holds the video, so a protected zone's marks are encrypted
//! with the rest of its index and are lost with the item only when the item is purged.

use crate::error::{Error, Result};
use crate::ids::{self, PUBLIC_ROOT};
use crate::library::Library;
use crate::model::Mark;
use rusqlite::{Connection, params};

/// Enough for any video, small enough that a damaged request cannot fill the index.
pub(crate) const MAX_MARKS: i64 = 500;
const MAX_NAME_CHARS: usize = 120;
/// Same bound as a video's length (see `set_video_meta`).
const MAX_AT_MS: u64 = 7 * 24 * 3_600_000;

/// A name to keep: trimmed, no control characters, not too long. Empty is allowed (the app shows "Mark 3").
fn clean_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.chars().count() > MAX_NAME_CHARS || name.chars().any(char::is_control) {
        return Err(Error::InvalidRequest);
    }
    Ok(name.to_owned())
}

/// The marks of an item, earliest first. Used by the trash too, to keep them with a deleted video.
pub(crate) fn list(conn: &Connection, item_id: &str) -> Result<Vec<Mark>> {
    let mut stmt = conn.prepare("SELECT id, at_ms, name FROM marks WHERE item_id = ?1 ORDER BY at_ms, id")?;
    let rows = stmt.query_map([item_id], |r| Ok(Mark { id: r.get(0)?, at_ms: r.get::<_, i64>(1)? as u64, name: r.get(2)? }))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Marks belong to anything with a timeline: a video or a song.
fn require_video(conn: &Connection, id: &str) -> Result<()> {
    if !ids::is_valid_id(id) || id == PUBLIC_ROOT {
        return Err(Error::NotFound);
    }
    let kind: String = conn.query_row("SELECT kind FROM items WHERE id = ?1", [id], |r| r.get(0))?;
    if kind == "video" || kind == "audio" { Ok(()) } else { Err(Error::Unsupported) }
}

impl Library {
    /// The marks of a video, earliest first.
    pub fn marks(&self, item_id: &str) -> Result<Vec<Mark>> {
        self.with_item(item_id, |conn| {
            require_video(conn, item_id)?;
            list(conn, item_id)
        })
    }

    /// Flags the moment `at_ms` of a video. The name may be empty.
    pub fn add_mark(&self, item_id: &str, at_ms: u64, name: &str) -> Result<Mark> {
        if at_ms > MAX_AT_MS {
            return Err(Error::InvalidRequest);
        }
        let name = clean_name(name)?;
        self.with_item(item_id, |conn| {
            require_video(conn, item_id)?;
            let held: i64 = conn.query_row("SELECT COUNT(*) FROM marks WHERE item_id = ?1", [item_id], |r| r.get(0))?;
            if held >= MAX_MARKS {
                return Err(Error::InvalidRequest);
            }
            conn.execute("INSERT INTO marks (item_id, at_ms, name) VALUES (?1, ?2, ?3)", params![item_id, at_ms as i64, name])?;
            Ok(Mark { id: conn.last_insert_rowid(), at_ms, name })
        })
    }

    /// Gives a mark another name (empty to go back to the app's own numbering).
    pub fn rename_mark(&self, item_id: &str, mark_id: i64, name: &str) -> Result<()> {
        let name = clean_name(name)?;
        self.with_item(item_id, |conn| {
            require_video(conn, item_id)?;
            let changed = conn.execute("UPDATE marks SET name = ?1 WHERE id = ?2 AND item_id = ?3", params![name, mark_id, item_id])?;
            if changed == 0 { Err(Error::NotFound) } else { Ok(()) }
        })
    }

    /// Takes a mark away.
    pub fn delete_mark(&self, item_id: &str, mark_id: i64) -> Result<()> {
        self.with_item(item_id, |conn| {
            require_video(conn, item_id)?;
            let changed = conn.execute("DELETE FROM marks WHERE id = ?1 AND item_id = ?2", params![mark_id, item_id])?;
            if changed == 0 { Err(Error::NotFound) } else { Ok(()) }
        })
    }
}
