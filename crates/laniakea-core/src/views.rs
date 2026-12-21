//! How each folder is shown: sort order and view mode, chosen per folder in
//! the UI. A folder without a choice inherits its parent's; the UI resolves
//! that. Only the library root and Public folders are stored here, since this
//! index is unencrypted (GDD 6.4); protected zones keep theirs per session.

use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use crate::error::{Error, Result};
use crate::ids;
use crate::library::{Library, ROOT};

/// The two per-folder choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewField {
    Sort,
    Mode,
}

impl ViewField {
    fn column(self) -> &'static str {
        match self {
            ViewField::Sort => "sort",
            ViewField::Mode => "mode",
        }
    }

    /// Values the UI may store; anything else is refused.
    fn allows(self, value: &str) -> bool {
        match self {
            ViewField::Sort => matches!(value, "newest" | "oldest" | "name" | "size"),
            ViewField::Mode => matches!(value, "masonry" | "cards" | "list" | "headlines"),
        }
    }
}

/// A folder's own choices; `None` means inherited.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderView {
    pub folder_id: String,
    pub sort: Option<String>,
    pub mode: Option<String>,
}

/// One change: set a folder's choice, or clear it (`None`) to inherit again.
#[derive(Debug, Clone)]
pub struct ViewChange {
    pub folder_id: String,
    pub field: ViewField,
    pub value: Option<String>,
}

impl Library {
    /// Every stored choice, for folders that still exist.
    pub fn folder_views(&self) -> Result<Vec<FolderView>> {
        let conn = self.db();
        let mut stmt = conn.prepare(
            "SELECT v.folder_id, v.sort, v.mode FROM folder_views v
             WHERE v.folder_id = ?1 OR EXISTS (SELECT 1 FROM folders f WHERE f.id = v.folder_id)",
        )?;
        let rows = stmt.query_map([ROOT], |r| {
            Ok(FolderView { folder_id: r.get(0)?, sort: r.get(1)?, mode: r.get(2)? })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Applies changes all together, or none if one is invalid.
    pub fn set_folder_views(&self, changes: &[ViewChange]) -> Result<()> {
        let mut conn = self.db();
        let tx = conn.transaction()?;
        for change in changes {
            let known = change.folder_id == ROOT
                || (ids::is_valid_id(&change.folder_id)
                    && tx
                        .query_row("SELECT 1 FROM folders WHERE id = ?1", [&change.folder_id], |_| Ok(()))
                        .optional()?
                        .is_some());
            let valid_value = change.value.as_deref().is_none_or(|v| change.field.allows(v));
            if !known || !valid_value {
                return Err(Error::InvalidRequest);
            }
            let column = change.field.column();
            tx.execute(
                &format!(
                    "INSERT INTO folder_views (folder_id, {column}) VALUES (?1, ?2)
                     ON CONFLICT (folder_id) DO UPDATE SET {column} = excluded.{column}"
                ),
                params![change.folder_id, change.value],
            )?;
        }
        tx.execute("DELETE FROM folder_views WHERE sort IS NULL AND mode IS NULL", [])?;
        tx.commit()?;
        Ok(())
    }
}
