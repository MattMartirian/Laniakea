//! "Pick up where I left off": a video or a song the user marked to follow. A marked file remembers where it
//! stopped and opens there; every other file opens at the start. The choice is per file, kept in the index of
//! the zone that holds the file (so it is encrypted with a protected zone's index), and it travels with the file
//! through the trash.

use crate::error::{Error, Result};
use crate::ids::{self, PUBLIC_ROOT};
use crate::library::Library;
use rusqlite::{Connection, OptionalExtension, params};

/// Same bound as a video's length (see `set_video_meta`).
const MAX_AT_MS: u64 = 7 * 24 * 3_600_000;

/// Where a followed file was left, in milliseconds; `None` when it is not followed. The trash uses it too.
pub(crate) fn get(conn: &Connection, item_id: &str) -> Result<Option<i64>> {
    Ok(conn.query_row("SELECT at_ms FROM resume WHERE item_id = ?1", [item_id], |r| r.get(0)).optional()?)
}

/// Only what has a timeline can be followed: a video or a song.
fn require_timed(conn: &Connection, id: &str) -> Result<()> {
    if !ids::is_valid_id(id) || id == PUBLIC_ROOT {
        return Err(Error::NotFound);
    }
    let kind: String = conn.query_row("SELECT kind FROM items WHERE id = ?1", [id], |r| r.get(0)).optional()?.ok_or(Error::NotFound)?;
    if kind == "video" || kind == "audio" { Ok(()) } else { Err(Error::Unsupported) }
}

impl Library {
    /// Where the file was left if the user follows it, or `None` if they do not.
    pub fn resume_point(&self, item_id: &str) -> Result<Option<u64>> {
        self.with_item(item_id, |conn| {
            require_timed(conn, item_id)?;
            Ok(get(conn, item_id)?.map(|at| at.max(0) as u64))
        })
    }

    /// Starts following the file (at `at_ms`, which keeps the earlier point when not given) or stops following it.
    pub fn set_following(&self, item_id: &str, following: bool, at_ms: Option<u64>) -> Result<()> {
        if at_ms.is_some_and(|at| at > MAX_AT_MS) {
            return Err(Error::InvalidRequest);
        }
        self.with_item(item_id, |conn| {
            require_timed(conn, item_id)?;
            if following {
                let at = at_ms.map(|a| a as i64);
                conn.execute(
                    "INSERT INTO resume (item_id, at_ms) VALUES (?1, COALESCE(?2, 0))
                     ON CONFLICT(item_id) DO UPDATE SET at_ms = COALESCE(?2, at_ms)",
                    params![item_id, at],
                )?;
            } else {
                conn.execute("DELETE FROM resume WHERE item_id = ?1", [item_id])?;
            }
            Ok(())
        })
    }

    /// Remembers where a followed file stopped. A file that is not followed ignores it, so a stray save cannot
    /// turn the choice on.
    pub fn save_resume_point(&self, item_id: &str, at_ms: u64) -> Result<()> {
        if at_ms > MAX_AT_MS {
            return Err(Error::InvalidRequest);
        }
        self.with_item(item_id, |conn| {
            require_timed(conn, item_id)?;
            conn.execute("UPDATE resume SET at_ms = ?2 WHERE item_id = ?1", params![item_id, at_ms as i64])?;
            Ok(())
        })
    }
}
