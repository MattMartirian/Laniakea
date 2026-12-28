//! Manual order: where the user placed items and subfolders in a view. Every folder, and
//! the root, keeps its own order of what it shows (`view_order`), so the same
//! item can sit differently in its own folder and in a parent that lists its
//! subfolders' items. Moving an item to another folder resets its places
//! (it then lands at the start of the new folder, like any new item).
//!
//! Every entry a view lists has a stored position, with gaps between them: a
//! page reads the positions through an index instead of sorting the view, and
//! moving something rewrites only what moved. Entries nobody placed yet get
//! their position the first time the view is read ("settling"), at the start,
//! newest first, folders before items.

use std::collections::HashSet;

use rusqlite::{Connection, params};

use crate::error::{Error, Result};
use crate::ids;
use crate::library::{Library, ROOT};
use crate::query::SUBTREE;

/// Distance between neighbours when positions are handed out.
const GAP: i64 = 1 << 16;

impl Library {
    /// Gives a stored position to everything `view_id` lists that has none yet
    /// (the items of subfolders too).
    /// Cheap when nothing is new, and free once the view is known to be settled.
    pub(crate) fn settle(&self, conn: &Connection, view_id: &str, _deep: bool) -> Result<()> {
        // A folder is always settled with the items of its subfolders, so looking under it, filtering
        // or reordering never needs a second pass.
        let deep = true;
        // Each index has its own views (the root exists in every zone), so the cache key names the database.
        let key = format!("{}|{view_id}", conn.path().unwrap_or(""));
        if self.is_settled(&key, deep) {
            return Ok(());
        }
        let at_root = view_id == ROOT;
        let (head, items_where) = if at_root {
            ("WITH sub(id) AS (SELECT ?1)", "1")
        } else if deep {
            (SUBTREE, "i.folder_id IN (SELECT id FROM sub)")
        } else {
            ("WITH sub(id) AS (SELECT ?1)", "i.folder_id = ?1")
        };
        let lowest = |conn: &Connection| -> Result<i64> {
            Ok(conn
                .query_row(
                    "SELECT MIN(p) FROM (SELECT MIN(position) p FROM view_order WHERE view_id = ?1
                                         UNION ALL SELECT MIN(position) FROM view_folder_order WHERE view_id = ?1)",
                    [view_id],
                    |r| r.get::<_, Option<i64>>(0),
                )?
                .unwrap_or(0))
        };
        let tx = conn.unchecked_transaction()?;
        // Items first, in one statement, newest first and all below what is placed; then the
        // subfolders go below those, so they come before the items.
        let low = lowest(&tx)?;
        tx.execute(
            &format!(
                "{head} INSERT INTO view_order (view_id, item_id, position)
                 SELECT ?1, id, ?2 - ?3 * (total - n + 1) FROM (
                    SELECT i.id AS id, ROW_NUMBER() OVER (ORDER BY i.added DESC, i.id) AS n, COUNT(*) OVER () AS total
                    FROM items i WHERE {items_where}
                    AND NOT EXISTS (SELECT 1 FROM view_order WHERE view_id = ?1 AND item_id = i.id))"
            ),
            params![view_id, low, GAP],
        )?;
        if !at_root {
            let fresh: Vec<String> = {
                let mut stmt = tx.prepare(
                    "SELECT f.id FROM folders f WHERE f.parent_id = ?1 AND f.vault != 3
                     AND NOT EXISTS (SELECT 1 FROM view_folder_order WHERE view_id = ?1 AND folder_id = f.id) ORDER BY f.id",
                )?;
                stmt.query_map([view_id], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<_>>()?
            };
            let low = lowest(&tx)?;
            let mut folder = tx.prepare("INSERT INTO view_folder_order (view_id, folder_id, position) VALUES (?1, ?2, ?3)")?;
            for (n, id) in fresh.iter().enumerate() {
                folder.execute(params![view_id, id, low - GAP * (fresh.len() - n) as i64])?;
            }
        }
        tx.commit()?;
        self.mark_settled(&key, deep);
        Ok(())
    }

    /// What a view can place, in manual order: its items (`all_below` takes
    /// every item under the folder, otherwise only its direct ones; the root
    /// always has them all) and its direct subfolders, in one sequence.
    fn merged_order(&self, conn: &Connection, view_id: &str, all_below: bool) -> Result<Vec<(String, bool)>> {
        self.settle(conn, view_id, all_below)?;
        let direct_only = if view_id == ROOT || all_below { "" } else { "AND i.folder_id = ?1" };
        let sql = format!(
            "SELECT id, is_folder FROM (
                SELECT vo.item_id AS id, 0 AS is_folder, vo.position AS pos FROM view_order vo
                JOIN items i ON i.id = vo.item_id WHERE vo.view_id = ?1 {direct_only}
                UNION ALL
                SELECT vf.folder_id, 1, vf.position FROM view_folder_order vf
                JOIN folders f ON f.id = vf.folder_id WHERE vf.view_id = ?1 AND f.parent_id = ?1
             ) ORDER BY pos, is_folder DESC, id"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([view_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? != 0)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    fn place_of(conn: &Connection, view_id: &str, id: &str) -> Result<Option<i64>> {
        let mut stmt = conn.prepare(
            "SELECT position FROM view_order WHERE view_id = ?1 AND item_id = ?2
             UNION ALL SELECT position FROM view_folder_order WHERE view_id = ?1 AND folder_id = ?2",
        )?;
        let mut rows = stmt.query(params![view_id, id])?;
        Ok(rows.next()?.map(|r| r.get(0)).transpose()?)
    }

    /// The closest entry before (`below`) or after a position that is not among `skip`.
    fn neighbour(conn: &Connection, view_id: &str, at: Option<i64>, before: bool, skip: &HashSet<&str>) -> Result<Option<i64>> {
        let limit = skip.len() as i64 + 1;
        let (cmp, dir) = if before { ("<", "DESC") } else { (">", "ASC") };
        let bound = if at.is_some() { format!("AND position {cmp} ?2") } else { String::new() };
        let sql = format!(
            "SELECT id, position FROM (
                SELECT * FROM (SELECT item_id AS id, position FROM view_order WHERE view_id = ?1 {bound}
                               ORDER BY position {dir} LIMIT {limit})
                UNION ALL
                SELECT * FROM (SELECT folder_id, position FROM view_folder_order WHERE view_id = ?1 {bound}
                               ORDER BY position {dir} LIMIT {limit})
             ) ORDER BY position {dir}"
        );
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = match at {
            Some(at) => stmt.query(params![view_id, at])?,
            None => stmt.query([view_id])?,
        };
        while let Some(row) = rows.next()? {
            if !skip.contains(row.get::<_, String>(0)?.as_str()) {
                return Ok(Some(row.get(1)?));
            }
        }
        Ok(None)
    }

    /// Stores `order` as the whole manual order of the view, evenly spaced.
    fn rewrite(conn: &Connection, view_id: &str, order: &[(String, bool)]) -> Result<()> {
        let tx = conn.unchecked_transaction()?;
        {
            let mut item = tx.prepare(
                "INSERT INTO view_order (view_id, item_id, position) VALUES (?1, ?2, ?3)
                 ON CONFLICT (view_id, item_id) DO UPDATE SET position = excluded.position",
            )?;
            let mut folder = tx.prepare(
                "INSERT INTO view_folder_order (view_id, folder_id, position) VALUES (?1, ?2, ?3)
                 ON CONFLICT (view_id, folder_id) DO UPDATE SET position = excluded.position",
            )?;
            for (n, (id, is_folder)) in order.iter().enumerate() {
                let stmt = if *is_folder { &mut folder } else { &mut item };
                stmt.execute(params![view_id, id, GAP * n as i64])?;
            }
        }
        Ok(tx.commit()?)
    }

    /// Puts `ids` (items or subfolders, in the given order) right before
    /// `before`, or at the end when `before` is `None`, in the manual order
    /// of the view `view_id` (a folder, or the root). Everything else keeps
    /// its relative place, including items a search or tag filter currently
    /// hides. Only the entries that move are written, unless the gap they
    /// land in is too small, and then the view is spaced out again.
    pub fn reorder_items(&self, view_id: &str, ids: &[String], before: Option<&str>) -> Result<()> {
        if ids.iter().map(String::as_str).chain(before).any(|id| !ids::is_valid_id(id)) {
            return Err(Error::InvalidRequest);
        }
        // Files with a password of their own have no place in this order: they are listed after everything else.
        let before = before.filter(|id| !self.is_file_vault(id));
        let ids: Vec<&String> = ids.iter().filter(|id| !self.is_file_vault(id)).collect();
        if ids.is_empty() {
            return Ok(());
        }
        let conn = self.db();
        if view_id != ROOT {
            Self::require_folder(&conn, view_id)?;
        }
        self.settle(&conn, view_id, true)?;
        let mut moved: Vec<&str> = Vec::new();
        for id in ids {
            if !moved.contains(&id.as_str()) {
                moved.push(id);
            }
        }
        let moving: HashSet<&str> = moved.iter().copied().collect();
        if before.is_some_and(|b| moving.contains(b)) {
            return Err(Error::InvalidRequest);
        }
        // Whether each entry is a folder, which also says it belongs to the view.
        let mut kinds: Vec<bool> = Vec::new();
        for id in &moved {
            let is_folder = match Self::place_of(&conn, view_id, id)? {
                Some(_) => conn.query_row("SELECT 1 FROM view_folder_order WHERE view_id = ?1 AND folder_id = ?2", params![view_id, id], |_| Ok(())).is_ok(),
                None => return Err(Error::InvalidRequest),
            };
            kinds.push(is_folder);
        }
        let k = moved.len() as i64;
        for attempt in 0..2 {
            // Looked up each time: spacing the view out moves everything.
            let target = match before {
                Some(b) => Some(Self::place_of(&conn, view_id, b)?.ok_or(Error::InvalidRequest)?),
                None => None,
            };
            // Positions k entries can take: strictly between the entry before the spot and the one after.
            let fits: Option<Vec<i64>> = match target {
                Some(hi) => {
                    let lo = Self::neighbour(&conn, view_id, Some(hi), true, &moving)?;
                    match lo {
                        None => Some((0..k).map(|n| hi - GAP * (k - n)).collect()),
                        Some(lo) if (hi - lo) / (k + 1) >= 1 => {
                            let step = (hi - lo) / (k + 1);
                            Some((1..=k).map(|n| lo + step * n).collect())
                        }
                        Some(_) => None,
                    }
                }
                None => {
                    let last = Self::neighbour(&conn, view_id, None, true, &moving)?;
                    Some((1..=k).map(|n| last.unwrap_or(-GAP) + GAP * n).collect())
                }
            };
            if let Some(places) = fits {
                let tx = conn.unchecked_transaction()?;
                {
                    let mut item = tx.prepare("UPDATE view_order SET position = ?3 WHERE view_id = ?1 AND item_id = ?2")?;
                    let mut folder = tx.prepare("UPDATE view_folder_order SET position = ?3 WHERE view_id = ?1 AND folder_id = ?2")?;
                    for ((id, is_folder), place) in moved.iter().zip(&kinds).zip(places) {
                        let stmt = if *is_folder { &mut folder } else { &mut item };
                        stmt.execute(params![view_id, id, place])?;
                    }
                }
                return Ok(tx.commit()?);
            }
            if attempt == 0 {
                // No room between the neighbours: space the whole view out and look again.
                let all = self.merged_order(&conn, view_id, true)?;
                Self::rewrite(&conn, view_id, &all)?;
            }
        }
        // Still no room (more entries moved at once than the gap holds): write the whole order.
        let all = self.merged_order(&conn, view_id, true)?;
        let mut order: Vec<(String, bool)> = all.into_iter().filter(|(id, _)| !moving.contains(id.as_str())).collect();
        let at = match before {
            Some(b) => order.iter().position(|(id, _)| id == b).ok_or(Error::InvalidRequest)?,
            None => order.len(),
        };
        order.splice(at..at, moved.iter().zip(&kinds).map(|(id, f)| ((*id).to_owned(), *f)));
        Self::rewrite(&conn, view_id, &order)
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
        self.settle(&conn, view_id, deep)?;
        // Few subfolders, many items: count the items before each folder through the index, instead of
        // walking the whole view. The view's own items only, unless it lists those of subfolders too.
        let direct = if deep { "" } else { "AND i.folder_id = ?1" };
        let folders: Vec<(String, i64)> = {
            let mut stmt = conn.prepare(
                "SELECT vf.folder_id, vf.position FROM view_folder_order vf JOIN folders f ON f.id = vf.folder_id
                 WHERE vf.view_id = ?1 AND f.parent_id = ?1 ORDER BY vf.position, vf.folder_id",
            )?;
            stmt.query_map([view_id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?
        };
        let mut count = conn.prepare(&format!(
            "SELECT COUNT(*) FROM view_order vo JOIN items i ON i.id = vo.item_id
             WHERE vo.view_id = ?1 AND vo.position < ?2 {direct}"
        ))?;
        let mut slots = Vec::with_capacity(folders.len());
        for (id, position) in folders {
            let before: i64 = count.query_row(params![view_id, position], |r| r.get(0))?;
            slots.push((id, before.max(0) as u64));
        }
        Ok(slots)
    }
}
