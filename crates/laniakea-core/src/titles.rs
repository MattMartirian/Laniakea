//! Item titles: the name shown for a file, apart from its name on disk.

use rusqlite::params;

use crate::error::{Error, Result};
use crate::import::title_of;
use crate::library::Library;

const MAX_TITLE_CHARS: usize = 200;

impl Library {
    /// Sets the title shown for an item; the file on disk keeps its name.
    /// An empty title goes back to the file's own name. Returns the title
    /// now shown.
    pub fn set_item_title(&self, id: &str, title: &str) -> Result<String> {
        let title = title.trim();
        if title.chars().count() > MAX_TITLE_CHARS || title.chars().any(char::is_control) {
            return Err(Error::InvalidName);
        }
        Self::set_title_in(&self.db(), id, title)
    }

    /// Sets a title on one index (Public's, or an open zone's).
    pub(crate) fn set_title_in(conn: &rusqlite::Connection, id: &str, title: &str) -> Result<String> {
        let title = title.trim();
        if title.chars().count() > MAX_TITLE_CHARS || title.chars().any(char::is_control) {
            return Err(Error::InvalidName);
        }
        let file_name: String =
            conn.query_row("SELECT file_name FROM items WHERE id = ?1", [id], |r| r.get(0))?;
        let shown = if title.is_empty() { title_of(&file_name) } else { title.to_owned() };
        conn.execute("UPDATE items SET title = ?1 WHERE id = ?2", params![shown, id])?;
        Ok(shown)
    }
}
