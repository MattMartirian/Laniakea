//! Public folders: the tree, creating and renaming. Each folder is a real
//! directory under `Public/`, so the index and the disk change together.

use std::collections::HashMap;
use std::fs;

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::{Error, Result};
use crate::ids::{self, PRIVATE_ROOT, PUBLIC_ROOT};
use crate::library::Library;
use crate::model::{FolderNode, ZoneKind};
use crate::names::check_name;

fn name_taken(conn: &Connection, parent: &str, name: &str, except: Option<&str>) -> Result<bool> {
    let found: Option<String> = conn
        .query_row(
            "SELECT id FROM folders WHERE parent_id = ?1 AND name = ?2 COLLATE NOCASE",
            params![parent, name],
            |r| r.get(0),
        )
        .optional()?;
    Ok(found.is_some_and(|id| Some(id.as_str()) != except))
}

impl Library {
    /// The zones this session can see. Public is always open. Private is
    /// listed locked until 0.2 brings encrypted zones. Hidden is never
    /// listed (INV-S6).
    pub fn tree(&self) -> Result<Vec<FolderNode>> {
        let conn = self.db();
        let public = Self::folder_tree(&conn, PUBLIC_ROOT, ZoneKind::Public)?;
        let private = FolderNode {
            id: PRIVATE_ROOT.to_owned(),
            name: String::new(),
            zone: ZoneKind::Private,
            zone_root: true,
            count: None,
            locked: true,
            children: Vec::new(),
        };
        Ok(vec![public, private])
    }

    /// The folders of an open protected zone, from its encrypted index. A closed zone is [`Error::Locked`].
    pub fn zone_tree(&self, kind: ZoneKind) -> Result<FolderNode> {
        if kind == ZoneKind::Public {
            return Err(Error::InvalidRequest);
        }
        self.with_zone(kind, |conn| Self::folder_tree(conn, crate::ids::root_of(kind), kind))
    }

    /// One zone's folder tree, rooted at `root`, with how many items each folder holds directly.
    fn folder_tree(conn: &Connection, root: &str, zone: ZoneKind) -> Result<FolderNode> {
        let mut stmt = conn.prepare(
            "SELECT f.id, f.parent_id, f.name,
                    (SELECT COUNT(*) FROM items i WHERE i.folder_id = f.id)
             FROM folders f ORDER BY f.name COLLATE NOCASE",
        )?;
        let mut children: HashMap<Option<String>, Vec<(String, String, u64)>> = HashMap::new();
        let rows = stmt.query_map([], |r| {
            Ok((r.get::<_, Option<String>>(1)?, (r.get(0)?, r.get(2)?, r.get::<_, i64>(3)?.max(0) as u64)))
        })?;
        for row in rows {
            let (parent, entry) = row?;
            children.entry(parent).or_default().push(entry);
        }

        fn build(
            zone: ZoneKind,
            root: &str,
            id: &str,
            name: &str,
            count: u64,
            children: &HashMap<Option<String>, Vec<(String, String, u64)>>,
            depth: usize,
        ) -> FolderNode {
            let kids = if depth > 256 { None } else { children.get(&Some(id.to_owned())) };
            FolderNode {
                id: id.to_owned(),
                name: name.to_owned(),
                zone,
                zone_root: id == root,
                count: Some(count),
                locked: false,
                children: kids
                    .into_iter()
                    .flatten()
                    .map(|(cid, cname, ccount)| build(zone, root, cid, cname, *ccount, children, depth + 1))
                    .collect(),
            }
        }

        let root_count = children
            .get(&None)
            .and_then(|roots| roots.iter().find(|(id, _, _)| id == root))
            .map_or(0, |(_, _, count)| *count);
        Ok(build(zone, root, root, "", root_count, &children, 0))
    }

    /// Creates a folder inside `parent_id` and returns its id.
    pub fn create_folder(&self, parent_id: &str, name: &str) -> Result<String> {
        let name = check_name(name)?;
        self.unsettle();
        let conn = self.db();
        Self::require_folder(&conn, parent_id)?;
        if name_taken(&conn, parent_id, &name, None)? {
            return Err(Error::NameTaken);
        }
        let dir = self.folder_dir(&conn, parent_id)?.join(&name);
        // An existing directory (made in the Explorer) is adopted, not an error.
        fs::create_dir_all(&dir)?;
        let id = ids::new_id();
        conn.execute(
            "INSERT INTO folders (id, parent_id, name) VALUES (?1, ?2, ?3)",
            params![id, parent_id, name],
        )?;
        Ok(id)
    }

    /// Renames a folder and its directory.
    pub fn rename_folder(&self, id: &str, name: &str) -> Result<()> {
        let name = check_name(name)?;
        if id == PUBLIC_ROOT {
            return Err(Error::InvalidRequest);
        }
        let _files = self.files_lock();
        let conn = self.db();
        Self::require_folder(&conn, id)?;
        let parent: String = conn.query_row("SELECT parent_id FROM folders WHERE id = ?1", [id], |r| r.get(0))?;
        if name_taken(&conn, &parent, &name, Some(id))? {
            return Err(Error::NameTaken);
        }
        let from = self.folder_dir(&conn, id)?;
        let to = from.with_file_name(&name);
        // A case-only rename is the same directory on Windows.
        let same_dir = from.file_name().is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(&name));
        if to.exists() && !same_dir {
            return Err(Error::NameTaken);
        }
        if from.exists() {
            fs::rename(&from, &to)?;
        } else {
            fs::create_dir_all(&to)?;
        }
        if let Err(err) = conn.execute("UPDATE folders SET name = ?1 WHERE id = ?2", params![name, id]) {
            // Put the directory back so disk and index still agree.
            let _ = fs::rename(&to, &from);
            return Err(err.into());
        }
        Ok(())
    }
}
