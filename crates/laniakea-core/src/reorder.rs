//! Manual order: where the user placed items inside a folder. The position
//! lives on the item, so it is per folder by construction, it survives a
//! switch to another sort, and moving an item elsewhere resets it (it then
//! lands at the start of the new folder, like any new item).

use std::collections::HashSet;

use rusqlite::params;

use crate::error::{Error, Result};
use crate::ids;
use crate::library::Library;

impl Library {
    /// Puts `ids` (in the given order) right before `before`, or at the end
    /// when `before` is `None`, in the folder's manual order. Everything
    /// else keeps its relative place.
    pub fn reorder_items(&self, folder_id: &str, ids: &[String], before: Option<&str>) -> Result<()> {
        if ids.iter().map(String::as_str).chain(before).any(|id| !ids::is_valid_id(id)) {
            return Err(Error::InvalidRequest);
        }
        let mut conn = self.db();
        Self::require_folder(&conn, folder_id)?;
        // The same order the listing uses, so what the user saw is what moves.
        let all: Vec<String> = {
            let mut stmt = conn
                .prepare("SELECT id FROM items WHERE folder_id = ?1 ORDER BY position, added DESC, id")?;
            stmt.query_map([folder_id], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?
        };
        let known: HashSet<&str> = all.iter().map(String::as_str).collect();
        let moving: HashSet<&str> = ids.iter().map(String::as_str).collect();
        if ids.iter().any(|id| !known.contains(id.as_str())) || before.is_some_and(|b| moving.contains(b)) {
            return Err(Error::InvalidRequest);
        }
        let mut order: Vec<&str> = all.iter().map(String::as_str).filter(|id| !moving.contains(id)).collect();
        let at = match before {
            Some(b) => order.iter().position(|id| *id == b).ok_or(Error::InvalidRequest)?,
            None => order.len(),
        };
        let mut moved: Vec<&str> = Vec::new();
        for id in ids {
            if !moved.contains(&id.as_str()) {
                moved.push(id);
            }
        }
        order.splice(at..at, moved);
        let tx = conn.transaction()?;
        {
            let mut set = tx.prepare("UPDATE items SET position = ?1 WHERE id = ?2")?;
            for (position, id) in order.iter().enumerate() {
                set.execute(params![position as i64, id])?;
            }
        }
        tx.commit()?;
        Ok(())
    }
}
