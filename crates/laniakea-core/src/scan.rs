//! Reconciles the index with the `Public/` folder, which the user may change
//! from the Explorer: new folders and images are added, files that vanished
//! are flagged missing (shown in red, GDD 5.5), and files edited there are
//! quietly brought up to date (OD-19). Nothing is ever deleted here.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::error::Result;
use crate::ids::{self, PUBLIC_ROOT};
use crate::import::{millis, now_millis, title_of};
use crate::library::Library;
use crate::media;
use crate::model::ItemKind;
use crate::names::check_name;

const MAX_DEPTH: usize = 64;

#[derive(Debug, Default, Clone, Serialize)]
pub struct ScanReport {
    pub folders_added: u64,
    pub items_added: u64,
    /// Files edited outside the app whose size, picture and thumbnail were brought up to date.
    pub items_refreshed: u64,
    pub missing: u64,
}

fn child_folder(conn: &Connection, parent: &str, name: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT id FROM folders WHERE parent_id = ?1 AND name = ?2 COLLATE NOCASE",
            params![parent, name],
            |r| r.get(0),
        )
        .optional()?)
}

/// What the index remembers of a file already in it: its id, kind, size and modification time.
fn indexed(conn: &Connection, folder: &str, file: &str) -> Result<Option<(String, String, i64, i64)>> {
    Ok(conn
        .query_row(
            "SELECT id, kind, size, modified FROM items WHERE folder_id = ?1 AND file_name = ?2 COLLATE NOCASE",
            params![folder, file],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?)
}

impl Library {
    /// Brings an item up to date with its file after the file was changed from outside. An image is looked at again
    /// for its size, and the thumbnail kept for it is dropped so the next look draws it from the new picture. A file
    /// that cannot be read as what it was is left as it is, and tried again at the next scan. Says whether it changed.
    fn refresh_item(&self, id: &str, kind: &str, path: &Path, meta: &fs::Metadata) -> bool {
        let (width, height) = if kind == ItemKind::Image.as_str() {
            let Ok(bytes) = media::read_file(path) else { return false };
            let Ok(size) = self.decoder.probe(bytes) else { return false };
            size
        } else {
            // A video keeps the length and the frame the player gave it; a song's details are read again by their own check.
            let conn = self.db();
            let Ok(old) = conn.query_row("SELECT width, height FROM items WHERE id = ?1", [id], |r| Ok((r.get::<_, u32>(0)?, r.get::<_, u32>(1)?))) else {
                return false;
            };
            old
        };
        let done = self
            .db()
            .execute(
                "UPDATE items SET size = ?1, modified = ?2, width = ?3, height = ?4, hash = '' WHERE id = ?5",
                params![meta.len() as i64, millis(meta.modified()), width, height, id],
            )
            .is_ok();
        if done && kind != ItemKind::Video.as_str() {
            let _ = fs::remove_file(self.layout.thumb_path(id));
        }
        done
    }

    /// Brings the index in line with the disk. Safe to run at any time; file
    /// changes made through the app wait until it ends.
    /// Also purges trash entries that are past their time.
    pub fn scan(&self) -> Result<ScanReport> {
        let files = self.files_lock();
        let mut report = ScanReport::default();
        let mut dirs: HashMap<String, PathBuf> = HashMap::new();
        self.unsettle();
        self.scan_dir(&self.layout.public_dir(), PUBLIC_ROOT, 0, &mut report, &mut dirs)?;
        // Reads may have settled views while the scan inserted: settle again at the next read.
        self.unsettle();
        report.missing = self.flag_missing(&dirs)?;
        drop(files);
        self.purge_trash()?;
        Ok(report)
    }

    fn scan_dir(
        &self,
        dir: &Path,
        folder_id: &str,
        depth: usize,
        report: &mut ScanReport,
        dirs: &mut HashMap<String, PathBuf>,
    ) -> Result<()> {
        dirs.insert(folder_id.to_owned(), dir.to_owned());
        let Ok(entries) = fs::read_dir(dir) else { return Ok(()) };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            // Links and junctions could point outside the library: skip them.
            if kind.is_symlink() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            // Dot files include our own half-written `.name.part` copies.
            let Ok(name) = check_name(&name) else { continue };
            let path = entry.path();
            if kind.is_dir() {
                if depth >= MAX_DEPTH {
                    continue;
                }
                let child = {
                    let conn = self.db();
                    match child_folder(&conn, folder_id, &name)? {
                        Some(id) => id,
                        None => {
                            let id = ids::new_id();
                            conn.execute(
                                "INSERT INTO folders (id, parent_id, name) VALUES (?1, ?2, ?3)",
                                params![id, folder_id, name],
                            )?;
                            report.folders_added += 1;
                            id
                        }
                    }
                };
                self.scan_dir(&path, &child, depth + 1, report, dirs)?;
            } else if kind.is_file() && (media::has_image_extension(&path) || media::has_video_extension(&path) || media::has_audio_extension(&path)) {
                let known = indexed(&self.db(), folder_id, &name)?;
                if let Some((id, kind, size, modified)) = known {
                    // Edited in the Explorer (GDD OD-19): the change is accepted without a word. Nothing turns red;
                    // the index just catches up with the file.
                    let Ok(meta) = entry.metadata() else { continue };
                    if (meta.len() as i64, millis(meta.modified())) != (size, modified) && self.refresh_item(&id, &kind, &path, &meta) {
                        report.items_refreshed += 1;
                    }
                    continue;
                }
                let mut item_kind = ItemKind::Image;
                let (width, height) = if media::has_audio_extension(&path) || media::has_video_extension(&path) {
                    let Ok(head) = media::read_head(&path) else { continue };
                    if media::sniff_audio(&path, &head).is_some() {
                        item_kind = ItemKind::Audio;
                        media::AUDIO_PLACEHOLDER_SIZE
                    } else if media::has_video_extension(&path) && media::sniff_video(&head).is_some() {
                        item_kind = ItemKind::Video;
                        media::VIDEO_PLACEHOLDER_SIZE
                    } else {
                        continue;
                    }
                } else {
                    let Ok(bytes) = media::read_file(&path) else { continue };
                    let Ok(size) = self.decoder.probe(bytes) else { continue };
                    size
                };
                let Ok(meta) = entry.metadata() else { continue };
                // The hash is filled in later; it is only needed to verify moves.
                self.db().execute(
                    "INSERT INTO items (id, folder_id, file_name, title, kind, size, modified, added, width, height, hash)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, '')",
                    params![
                        ids::new_id(),
                        folder_id,
                        name,
                        title_of(&name),
                        item_kind.as_str(),
                        meta.len() as i64,
                        millis(meta.modified()),
                        now_millis(),
                        width,
                        height,
                    ],
                )?;
                report.items_added += 1;
            }
        }
        Ok(())
    }

    /// Sets or clears the missing flag of every item. Returns how many are missing.
    fn flag_missing(&self, dirs: &HashMap<String, PathBuf>) -> Result<u64> {
        let rows: Vec<(String, String, String, bool)> = {
            let conn = self.db();
            let mut stmt = conn.prepare("SELECT id, folder_id, file_name, missing FROM items")?;
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? != 0)))?
                .collect::<rusqlite::Result<_>>()?
        };
        let mut changes = Vec::new();
        let mut missing = 0;
        for (id, folder, file, was_missing) in rows {
            let exists = dirs.get(&folder).is_some_and(|dir| dir.join(&file).is_file());
            if !exists {
                missing += 1;
            }
            if exists == was_missing {
                changes.push((id, !exists));
            }
        }
        if !changes.is_empty() {
            let mut conn = self.db();
            let tx = conn.transaction()?;
            for (id, flag) in &changes {
                tx.execute("UPDATE items SET missing = ?1 WHERE id = ?2", params![*flag as i64, id])?;
            }
            tx.commit()?;
        }
        Ok(missing)
    }
}
