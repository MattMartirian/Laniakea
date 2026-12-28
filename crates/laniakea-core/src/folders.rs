//! Public folders: the tree, creating and renaming. Each folder is a real
//! directory under `Public/`, so the index and the disk change together.

use std::collections::HashMap;
use std::fs;

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::{Error, Result};
use crate::ids::{self, PRIVATE_ROOT, PUBLIC_ROOT};
use crate::library::Library;
use crate::model::{FolderNode, VaultId, ZoneKind};
use crate::names::check_name;
use crate::vault::NAME_HIDDEN;

fn name_taken(conn: &Connection, parent: &str, name: &str, except: Option<&str>) -> Result<bool> {
    let found: Option<String> =
        conn.query_row("SELECT id FROM folders WHERE parent_id = ?1 AND name = ?2 COLLATE NOCASE", params![parent, name], |r| r.get(0)).optional()?;
    Ok(found.is_some_and(|id| Some(id.as_str()) != except))
}

/// A zone as it is shown while it is locked.
fn locked(id: &str, zone: ZoneKind) -> FolderNode {
    FolderNode {
        id: id.to_owned(),
        name: String::new(),
        zone,
        zone_root: true,
        sealed: true,
        vault: false,
        name_hidden: false,
        count: None,
        locked: true,
        open_files: false,
        children: Vec::new(),
    }
}

/// Finds a folder in a tree that is shown.
fn find_node<'a>(nodes: &'a mut [FolderNode], id: &str) -> Option<&'a mut FolderNode> {
    nodes.iter_mut().find_map(|node| if node.id == id { Some(node) } else { find_node(&mut node.children, id) })
}

impl Library {
    /// The folders of Public, and Private as it is shown while it is locked. Hidden is never listed (INV-S6).
    pub fn tree(&self) -> Result<Vec<FolderNode>> {
        self.tree_across(&[])
    }

    /// The zones a session can see and their folders. `open` lists what it has open: a protected zone or a folder with a
    /// password of its own that is not there shows locked and says nothing of what it holds, and Hidden does not show.
    pub fn tree_across(&self, open: &[ZoneKind]) -> Result<Vec<FolderNode>> {
        let mut tree = vec![self.zone_folders(ZoneKind::Public, open)?];
        for zone in [ZoneKind::Private, ZoneKind::Hidden] {
            let node = if open.contains(&zone) { self.zone_folders(zone, open).ok() } else { None };
            match node {
                Some(node) => tree.push(node),
                None if zone == ZoneKind::Private => tree.push(locked(PRIVATE_ROOT, zone)),
                None => {}
            }
        }
        for zone in open {
            let ZoneKind::Vault(id) = zone else { continue };
            if let Some(node) = self.file_vault(*id).and_then(|(_, file)| find_node(&mut tree, &file.parent)) {
                node.open_files = true;
            }
        }
        Ok(tree)
    }

    /// The folders of an open protected zone, from its encrypted index. A closed zone is [`Error::Locked`].
    pub fn zone_tree(&self, kind: ZoneKind) -> Result<FolderNode> {
        if kind == ZoneKind::Public {
            return Err(Error::InvalidRequest);
        }
        self.zone_folders(kind, &[])
    }

    fn zone_folders(&self, kind: ZoneKind, open: &[ZoneKind]) -> Result<FolderNode> {
        let mut tree = self.with_index(kind, |conn| Self::folder_tree(conn, &ids::root_id(kind), kind))?;
        self.fill_vaults_in(&mut tree, kind, open, 0);
        Ok(tree)
    }

    /// Puts what is in the vaults that are open under their folders. `shown` is the zone the user sees all this in.
    fn fill_vaults_in(&self, node: &mut FolderNode, shown: ZoneKind, open: &[ZoneKind], depth: usize) {
        if let Some(own) = VaultId::parse(&node.id).filter(|_| node.vault && depth < 256) {
            let zone = ZoneKind::Vault(own);
            let inner = if open.contains(&zone) { self.with_zone(zone, |conn| Self::folder_tree(conn, &node.id, zone)).ok() } else { None };
            if let Some(inner) = inner {
                (node.count, node.children, node.locked) = (inner.count, inner.children, false);
                if node.name_hidden {
                    node.name = self.vault_name(own).unwrap_or_default();
                }
            }
        }
        node.zone = shown;
        node.children.iter_mut().for_each(|child| self.fill_vaults_in(child, shown, open, depth + 1));
    }

    /// One index's folder tree, rooted at `root`, with how many items each folder holds directly. A file with a password of
    /// its own is one of them, and not a folder.
    fn folder_tree(conn: &Connection, root: &str, zone: ZoneKind) -> Result<FolderNode> {
        struct Entry {
            id: String,
            name: String,
            count: u64,
            vault: i64,
        }
        let mut stmt = conn.prepare(
            "SELECT f.parent_id, f.id, f.name, (SELECT COUNT(*) FROM items i WHERE i.folder_id = f.id)
                    + (SELECT COUNT(*) FROM folders v WHERE v.parent_id = f.id AND v.vault = 3), f.vault
             FROM folders f WHERE f.vault != 3 ORDER BY f.name COLLATE NOCASE",
        )?;
        let mut children: HashMap<Option<String>, Vec<Entry>> = HashMap::new();
        let rows =
            stmt.query_map([], |r| Ok((r.get(0)?, Entry { id: r.get(1)?, name: r.get(2)?, count: r.get::<_, i64>(3)?.max(0) as u64, vault: r.get(4)? })))?;
        for row in rows {
            let (parent, entry) = row?;
            children.entry(parent).or_default().push(entry);
        }

        fn build(zone: ZoneKind, entry: &Entry, children: &HashMap<Option<String>, Vec<Entry>>, depth: usize) -> FolderNode {
            let kids = if depth > 256 { None } else { children.get(&Some(entry.id.clone())) };
            let (vault, name_hidden) = (entry.vault > 0, entry.vault == NAME_HIDDEN);
            FolderNode {
                id: entry.id.clone(),
                name: if name_hidden || depth == 0 { String::new() } else { entry.name.clone() },
                zone,
                zone_root: depth == 0,
                sealed: vault || zone != ZoneKind::Public,
                vault,
                name_hidden,
                count: if vault { None } else { Some(entry.count) },
                locked: vault,
                open_files: false,
                children: kids.into_iter().flatten().map(|kid| build(zone, kid, children, depth + 1)).collect(),
            }
        }

        let top = children.get(&None).and_then(|roots| roots.iter().find(|entry| entry.id == root)).ok_or(Error::Database)?;
        Ok(build(zone, top, &children, 0))
    }

    /// Creates a folder inside `parent_id` and returns its id.
    pub fn create_folder(&self, parent_id: &str, name: &str) -> Result<String> {
        let name = check_name(name)?;
        self.refuse_file_vault(parent_id)?;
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
        conn.execute("INSERT INTO folders (id, parent_id, name) VALUES (?1, ?2, ?3)", params![id, parent_id, name])?;
        Ok(id)
    }

    /// Renames a folder and its directory.
    pub fn rename_folder(&self, id: &str, name: &str) -> Result<()> {
        let name = check_name(name)?;
        if id == PUBLIC_ROOT {
            return Err(Error::InvalidRequest);
        }
        let _files = self.files_lock();
        if let ZoneKind::Vault(own) = self.zone_of_folder(id) {
            return self.rename_vault(own, &name);
        }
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
