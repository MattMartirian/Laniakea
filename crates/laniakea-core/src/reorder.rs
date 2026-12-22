//! Manual order: where the user placed items in a view. Every folder, and
//! the root, keeps its own order of what it shows (`view_order`), so the same
//! item can sit differently in its own folder and in a parent that lists its
//! subfolders' items. Moving an item to another folder resets its places
//! (it then lands at the start of the new folder, like any new item).

use std::collections::HashSet;

use rusqlite::params;

use crate::error::{Error, Result};
use crate::ids;
use crate::library::{Library, ROOT};
use crate::query::SUBTREE;

impl Library {
    /// Puts `ids` (in the given order) right before `before`, or at the end
    /// when `before` is `None`, in the manual order of the view `view_id`
    /// (a folder, or the root). Everything else keeps its relative place,
    /// including items a search or tag filter currently hides.
    pub fn reorder_items(&self, view_id: &str, ids: &[String], before: Option<&str>) -> Result<()> {
        if ids.iter().map(String::as_str).chain(before).any(|id| !ids::is_valid_id(id)) {
            return Err(Error::InvalidRequest);
        }
        let mut conn = self.db();
        let at_root = view_id == ROOT;
        if !at_root {
            Self::require_folder(&conn, view_id)?;
        }
        // Everything the view can list, in the order the listing uses, so
        // what the user saw is what moves. The root lists every item.
        let all: Vec<String> = {
            let sql = format!(
                "{} SELECT i.id FROM items i LEFT JOIN view_order vo ON vo.view_id = ?2 AND vo.item_id = i.id
                 {} ORDER BY vo.position, i.added DESC, i.id",
                if at_root { "WITH sub(id) AS (SELECT ?1)" } else { SUBTREE },
                if at_root { "" } else { "WHERE i.folder_id IN (SELECT id FROM sub)" },
            );
            let mut stmt = conn.prepare(&sql)?;
            stmt.query_map(params![view_id, view_id], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?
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
            let mut set = tx.prepare(
                "INSERT INTO view_order (view_id, item_id, position) VALUES (?1, ?2, ?3)
                 ON CONFLICT (view_id, item_id) DO UPDATE SET position = excluded.position",
            )?;
            for (position, id) in order.iter().enumerate() {
                set.execute(params![view_id, id, position as i64])?;
            }
        }
        tx.commit()?;
        Ok(())
    }
}
