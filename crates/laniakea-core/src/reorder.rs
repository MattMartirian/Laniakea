//! Manual order: where the user placed items and subfolders in a view. Every folder, and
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
    /// What a view can place, in the order the listing uses: its items
    /// (`all_below` takes every item under the folder, otherwise only its
    /// direct ones; the root always has them all) and its direct subfolders,
    /// in one sequence. Unplaced entries come first, folders before items,
    /// then the placed ones by position.
    fn merged_order(conn: &rusqlite::Connection, view_id: &str, all_below: bool) -> Result<Vec<(String, bool)>> {
        let at_root = view_id == ROOT;
        let (head, items_where) = if at_root {
            ("WITH sub(id) AS (SELECT ?1)", "")
        } else if all_below {
            (SUBTREE, "WHERE i.folder_id IN (SELECT id FROM sub)")
        } else {
            ("WITH sub(id) AS (SELECT ?1)", "WHERE i.folder_id = ?1")
        };
        let folders = if at_root {
            String::new()
        } else {
            "UNION ALL SELECT f.id, 1, vf.position, 0 FROM folders f
             LEFT JOIN view_folder_order vf ON vf.view_id = ?2 AND vf.folder_id = f.id
             WHERE f.parent_id = ?1"
                .to_owned()
        };
        let sql = format!(
            "{head} SELECT id, is_folder FROM (
                SELECT i.id AS id, 0 AS is_folder, vo.position AS pos, i.added AS added FROM items i
                LEFT JOIN view_order vo ON vo.view_id = ?2 AND vo.item_id = i.id {items_where}
                {folders}
             ) ORDER BY (pos IS NOT NULL), pos, is_folder DESC, added DESC, id"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params![view_id, view_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? != 0)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Puts `ids` (items or subfolders, in the given order) right before
    /// `before`, or at the end when `before` is `None`, in the manual order
    /// of the view `view_id` (a folder, or the root). Everything else keeps
    /// its relative place, including items a search or tag filter currently
    /// hides.
    pub fn reorder_items(&self, view_id: &str, ids: &[String], before: Option<&str>) -> Result<()> {
        if ids.iter().map(String::as_str).chain(before).any(|id| !ids::is_valid_id(id)) {
            return Err(Error::InvalidRequest);
        }
        let mut conn = self.db();
        if view_id != ROOT {
            Self::require_folder(&conn, view_id)?;
        }
        // The same order the listing uses, so what the user saw is what moves.
        let all = Self::merged_order(&conn, view_id, true)?;
        let kind: std::collections::HashMap<&str, bool> = all.iter().map(|(id, f)| (id.as_str(), *f)).collect();
        let moving: HashSet<&str> = ids.iter().map(String::as_str).collect();
        if ids.iter().any(|id| !kind.contains_key(id.as_str())) || before.is_some_and(|b| moving.contains(b)) {
            return Err(Error::InvalidRequest);
        }
        let mut order: Vec<&str> = all.iter().map(|(id, _)| id.as_str()).filter(|id| !moving.contains(id)).collect();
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
            let mut item = tx.prepare(
                "INSERT INTO view_order (view_id, item_id, position) VALUES (?1, ?2, ?3)
                 ON CONFLICT (view_id, item_id) DO UPDATE SET position = excluded.position",
            )?;
            let mut folder = tx.prepare(
                "INSERT INTO view_folder_order (view_id, folder_id, position) VALUES (?1, ?2, ?3)
                 ON CONFLICT (view_id, folder_id) DO UPDATE SET position = excluded.position",
            )?;
            for (position, id) in order.iter().enumerate() {
                let stmt = if kind[id] { &mut folder } else { &mut item };
                stmt.execute(params![view_id, id, position as i64])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// For each direct subfolder of `view_id`, how many of the view's listed
    /// items come before it in the manual order: where it sits among the files.
    /// `deep` says the view lists the items of subfolders too.
    pub fn folder_slots(&self, view_id: &str, deep: bool) -> Result<Vec<(String, u64)>> {
        if !ids::is_valid_id(view_id) {
            return Ok(Vec::new());
        }
        let conn = self.db();
        Self::require_folder(&conn, view_id)?;
        let mut items = 0u64;
        let mut slots = Vec::new();
        for (id, is_folder) in Self::merged_order(&conn, view_id, deep)? {
            if is_folder {
                slots.push((id, items));
            } else {
                items += 1;
            }
        }
        Ok(slots)
    }
}

