//! The equalizer settings of one video or song. They belong to the file, so they are kept in the index of the zone
//! that holds it (encrypted with a protected zone's index) and travel with the file through the trash. The service
//! never reads the settings: they are an opaque JSON object the player writes and reads back, so the only checks
//! here are that it is an object and that it stays small.

use crate::error::{Error, Result};
use crate::ids::{self, PUBLIC_ROOT};
use crate::library::Library;
use rusqlite::{Connection, OptionalExtension};

/// A generous bound: the largest real value (twelve free bands plus the other modes) is under 2 KB.
const MAX_BYTES: usize = 8 * 1024;

/// The stored settings as JSON text, or `None` when the file plays flat. The trash uses it too.
pub(crate) fn get(conn: &Connection, item_id: &str) -> Result<Option<String>> {
    Ok(conn.query_row("SELECT settings FROM eq WHERE item_id = ?1", [item_id], |r| r.get(0)).optional()?)
}

/// Only what has sound can be equalized: a video or a song.
fn require_sound(conn: &Connection, id: &str) -> Result<()> {
    if !ids::is_valid_id(id) || id == PUBLIC_ROOT {
        return Err(Error::NotFound);
    }
    let kind: String = conn.query_row("SELECT kind FROM items WHERE id = ?1", [id], |r| r.get(0)).optional()?.ok_or(Error::NotFound)?;
    if kind == "video" || kind == "audio" { Ok(()) } else { Err(Error::Unsupported) }
}

impl Library {
    /// The equalizer settings of the file as JSON text, or `None` when it has none.
    pub fn eq_settings(&self, item_id: &str) -> Result<Option<String>> {
        self.with_item(item_id, |conn| {
            require_sound(conn, item_id)?;
            get(conn, item_id)
        })
    }

    /// Saves the settings (a JSON object), or forgets them when `settings` is `None`.
    pub fn set_eq_settings(&self, item_id: &str, settings: Option<&str>) -> Result<()> {
        self.with_item(item_id, |conn| {
            require_sound(conn, item_id)?;
            match settings {
                Some(text) => {
                    if text.len() > MAX_BYTES || !serde_json::from_str::<serde_json::Value>(text).is_ok_and(|v| v.is_object()) {
                        return Err(Error::InvalidRequest);
                    }
                    conn.execute(
                        "INSERT INTO eq (item_id, settings) VALUES (?1, ?2) ON CONFLICT(item_id) DO UPDATE SET settings = ?2",
                        rusqlite::params![item_id, text],
                    )?;
                }
                None => {
                    conn.execute("DELETE FROM eq WHERE item_id = ?1", [item_id])?;
                }
            }
            Ok(())
        })
    }
}
