//! How each folder is shown: sort order, view mode and where its
//! subfolders go, chosen per folder in the UI. A choice made "for all subfolders" also holds for the folders
//! under it that have none of their own; the UI resolves that. Only the library root and Public folders are stored here, since this
//! index is unencrypted (GDD 6.4); protected zones keep theirs per session.

use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use crate::error::{Error, Result};
use crate::ids;
use crate::library::{Library, ROOT};

/// The per-folder choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewField {
    Sort,
    Mode,
    /// Subfolders before the items, after them, or not listed.
    Folders,
    /// Items of the subfolders listed too ("on"), or only the folder's own.
    Subitems,
}

impl ViewField {
    fn column(self) -> &'static str {
        match self {
            ViewField::Sort => "sort",
            ViewField::Mode => "mode",
            ViewField::Folders => "folders",
            ViewField::Subitems => "subitems",
        }
    }

    fn below_column(self) -> &'static str {
        match self {
            ViewField::Sort => "sort_below",
            ViewField::Mode => "mode_below",
            ViewField::Folders => "folders_below",
            ViewField::Subitems => "subitems_below",
        }
    }

    /// Values the UI may store; anything else is refused.
    fn allows(self, value: &str) -> bool {
        match self {
            ViewField::Sort => matches!(value, "newest" | "oldest" | "name" | "size" | "manual"),
            ViewField::Mode => matches!(value, "masonry" | "cards" | "list" | "headlines" | "galaxy"),
            ViewField::Folders => matches!(value, "first" | "last" | "among" | "none"),
            ViewField::Subitems => matches!(value, "on" | "off"),
        }
    }
}

/// A folder's own choices; `None` means inherited. `*_below` marks a choice
/// that also holds for the folders under it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderView {
    pub folder_id: String,
    pub sort: Option<String>,
    pub sort_below: bool,
    pub mode: Option<String>,
    pub mode_below: bool,
    pub folders: Option<String>,
    pub folders_below: bool,
    pub subitems: Option<String>,
    pub subitems_below: bool,
}

/// One change: set a folder's choice, or clear it (`None`) to inherit again.
#[derive(Debug, Clone)]
pub struct ViewChange {
    pub folder_id: String,
    pub field: ViewField,
    pub value: Option<String>,
    /// The choice also holds for the folders under this one.
    pub below: bool,
}

impl Library {
    /// Every stored choice, for folders that still exist.
    pub fn folder_views(&self) -> Result<Vec<FolderView>> {
        let conn = self.db();
        let mut stmt = conn.prepare(
            "SELECT v.folder_id, v.sort, v.sort_below, v.mode, v.mode_below, v.folders, v.folders_below, v.subitems, v.subitems_below
             FROM folder_views v
             WHERE v.folder_id = ?1 OR EXISTS (SELECT 1 FROM folders f WHERE f.id = v.folder_id)",
        )?;
        let rows = stmt.query_map([ROOT], |r| {
            Ok(FolderView {
                folder_id: r.get(0)?,
                sort: r.get(1)?,
                sort_below: r.get(2)?,
                mode: r.get(3)?,
                mode_below: r.get(4)?,
                folders: r.get(5)?,
                folders_below: r.get(6)?,
                subitems: r.get(7)?,
                subitems_below: r.get(8)?,
            })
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
            let below_column = change.field.below_column();
            let below = change.below && change.value.is_some();
            tx.execute(
                &format!(
                    "INSERT INTO folder_views (folder_id, {column}, {below_column}) VALUES (?1, ?2, ?3)
                     ON CONFLICT (folder_id) DO UPDATE
                     SET {column} = excluded.{column}, {below_column} = excluded.{below_column}"
                ),
                params![change.folder_id, change.value, below],
            )?;
        }
        tx.execute("DELETE FROM folder_views WHERE sort IS NULL AND mode IS NULL AND folders IS NULL AND subitems IS NULL", [])?;
        tx.commit()?;
        Ok(())
    }
}
