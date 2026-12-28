//! Where things live inside a library folder (GDD 5.5):
//!
//! ```text
//! <root>/
//!   laniakea.json      format version of this library
//!   Public/            real folders and files, readable from the Explorer
//!   index/public.db    index of the Public zone (SQLite)
//!   index/thumbs/      generated thumbnails of Public items
//!   zones.json         kind and random folder name of each protected zone (no secrets)
//!   <random>/          one protected zone (see zones.rs)
//!   trash/<id>/        deleted files and folders, until purged (GDD 5.6)
//! ```
//!
//! Private and Hidden zones arrive in 0.2 and 0.3 as randomly named folders.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// Library format this build writes. Older formats are migrated, newer ones
/// are refused (INV-D1, INV-D3).
pub const FORMAT: u32 = 1;

const MARKER: &str = "laniakea.json";
/// There while one library takes the place of another in the same folder (`backup/replace.rs`).
pub(crate) const SWAP: &str = ".laniakea-swap.json";

#[derive(Serialize, Deserialize)]
struct Marker {
    format: u32,
}

#[derive(Debug, Clone)]
pub struct Layout {
    root: PathBuf,
}

impl Layout {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn public_dir(&self) -> PathBuf {
        self.root.join("Public")
    }

    /// The list of protected zones (`zones.rs`). It holds no secrets.
    pub fn zones_file(&self) -> PathBuf {
        self.root.join("zones.json")
    }

    /// The master header (`laniakea-crypto`'s `MasterHeader`): the master key wrapped by the master password.
    pub fn master_header(&self) -> PathBuf {
        self.root.join("master.hdr")
    }

    /// A protected zone's key header, inside the zone's folder.
    pub fn zone_header(&self, dir: &str) -> PathBuf {
        self.zone_dir(dir).join("zone.hdr")
    }

    /// Where a protected zone keeps an item's sealed file: `data/<first two hex digits>/<item id>`.
    pub fn zone_data(&self, dir: &str, item_id: &str) -> PathBuf {
        self.zone_dir(dir).join("data").join(&item_id[..2]).join(item_id)
    }

    /// Where a protected zone keeps an item's sealed thumbnail.
    pub fn zone_thumb(&self, dir: &str, item_id: &str) -> PathBuf {
        self.zone_dir(dir).join("thumbs").join(&item_id[..2]).join(item_id)
    }

    /// Where a deleted item of a protected zone waits: `trash/<entry>/` inside the zone's folder.
    pub fn zone_trash(&self, dir: &str, entry: &str) -> PathBuf {
        self.zone_dir(dir).join("trash").join(entry)
    }

    /// A protected zone's encrypted index, inside its folder.
    pub fn zone_index(&self, dir: &str) -> PathBuf {
        self.zone_dir(dir).join("index.db")
    }

    /// A protected zone's own folder, named at random.
    pub fn zone_dir(&self, dir: &str) -> PathBuf {
        self.root.join(dir)
    }

    pub fn index_dir(&self) -> PathBuf {
        self.root.join("index")
    }

    pub fn public_db(&self) -> PathBuf {
        self.index_dir().join("public.db")
    }

    /// Where one deleted file or folder waits until it is purged.
    pub fn trash_dir(&self, entry_id: &str) -> PathBuf {
        self.root.join("trash").join(entry_id)
    }

    /// The thumbnail kept beside a trashed Public item, so the trash screen draws it once.
    pub fn trash_thumb(&self, entry_id: &str) -> PathBuf {
        self.root.join("trash").join(format!("{entry_id}.thumb"))
    }

    /// Thumbnails are spread over 256 subfolders by the first id byte.
    pub fn thumb_path(&self, item_id: &str) -> PathBuf {
        self.index_dir().join("thumbs").join(&item_id[..2]).join(item_id)
    }

    /// Everything kept about an item's picture or sound beside its thumbnail: the thumbnail itself, a song's
    /// description and the note that a song has no cover. All of it goes when the item does.
    pub fn thumb_leftovers(&self, item_id: &str) -> [PathBuf; 3] {
        let thumb = self.thumb_path(item_id);
        [thumb.with_extension("audio"), thumb.with_extension("nocover"), thumb]
    }

    /// True when `root` already holds a Laniakea library, even one whose replacement was cut halfway.
    pub fn exists(root: &Path) -> bool {
        root.join(MARKER).is_file() || root.join(SWAP).is_file()
    }

    /// Creates the folders and the format marker if missing, and refuses a
    /// library written by a newer version.
    pub fn prepare(&self) -> Result<()> {
        fs::create_dir_all(self.public_dir())?;
        fs::create_dir_all(self.index_dir().join("thumbs"))?;
        let marker = self.root.join(MARKER);
        match fs::read(&marker) {
            Ok(bytes) => {
                let found: Marker = serde_json::from_slice(&bytes).map_err(|_| Error::InvalidRequest)?;
                if found.format > FORMAT {
                    return Err(Error::FormatTooNew);
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                let json = serde_json::to_vec_pretty(&Marker { format: FORMAT }).expect("plain struct");
                fs::write(&marker, json)?;
            }
            Err(err) => return Err(err.into()),
        }
        Ok(())
    }
}
