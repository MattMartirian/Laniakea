//! The list of protected zones (GDD 5.5).
//!
//! `zones.json` at the library root says which random folder holds the Private zone and which holds the
//! Hidden one. It holds no key, no name and no count. Naming the Hidden zone here reveals nothing, because
//! every library has one from its first run (docs/protected-zones.md, OD-16): what stays secret is what is
//! inside, and that is encrypted.

use std::fs;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::ids::new_id;
use crate::layout::Layout;
use crate::model::ZoneKind;

/// Version of this file. A newer one is refused (INV-D3).
const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneEntry {
    pub kind: ZoneKind,
    /// The zone's folder name under the library root: 32 random hex digits.
    pub dir: String,
}

#[derive(Serialize, Deserialize)]
struct File {
    version: u32,
    zones: Vec<ZoneEntry>,
}

/// The protected zones of one library. The Public zone is never listed: it is not a folder of its own.
#[derive(Debug, Default)]
pub struct ZoneRegistry {
    entries: Vec<ZoneEntry>,
}

/// A folder name that is exactly what [`new_id`] makes. Anything else could point outside the library.
fn is_zone_dir(dir: &str) -> bool {
    dir.len() == 32 && dir.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl ZoneRegistry {
    /// Reads `zones.json`. A library that has none yet has no protected zones.
    pub fn load(layout: &Layout) -> Result<Self> {
        let bytes = match fs::read(layout.zones_file()) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(err) => return Err(err.into()),
        };
        let file: File = serde_json::from_slice(&bytes).map_err(|_| Error::InvalidRequest)?;
        if file.version > VERSION {
            return Err(Error::FormatTooNew);
        }
        let mut seen = Vec::new();
        for entry in &file.zones {
            let repeated = seen.contains(&entry.kind);
            if entry.kind == ZoneKind::Public || repeated || !is_zone_dir(&entry.dir) {
                return Err(Error::InvalidRequest);
            }
            seen.push(entry.kind);
        }
        Ok(Self { entries: file.zones })
    }

    pub fn entries(&self) -> &[ZoneEntry] {
        &self.entries
    }

    pub fn find(&self, kind: ZoneKind) -> Option<&ZoneEntry> {
        self.entries.iter().find(|e| e.kind == kind)
    }

    /// Makes the folder of a new zone, with a random name, and records it. There is one zone of each kind.
    pub fn add(&mut self, layout: &Layout, kind: ZoneKind) -> Result<&ZoneEntry> {
        if kind == ZoneKind::Public || self.find(kind).is_some() {
            return Err(Error::InvalidRequest);
        }
        let dir = new_id();
        fs::create_dir(layout.zone_dir(&dir))?;
        self.entries.push(ZoneEntry { kind, dir });
        if let Err(err) = self.save(layout) {
            // Not recorded, so not wanted: leave nothing behind.
            if let Some(entry) = self.entries.pop() {
                let _ = fs::remove_dir(layout.zone_dir(&entry.dir));
            }
            return Err(err);
        }
        Ok(self.entries.last().expect("just pushed"))
    }

    /// The content of a list with just these zones.
    pub(crate) fn file_of(zones: &[ZoneEntry]) -> Vec<u8> {
        serde_json::to_vec_pretty(&File { version: VERSION, zones: zones.to_vec() }).expect("plain structs")
    }

    /// Writes the file to a temporary name and renames it, so a crash leaves the old one or the new one.
    fn save(&self, layout: &Layout) -> Result<()> {
        let json = Self::file_of(&self.entries);
        let target = layout.zones_file();
        let temp = target.with_extension("json.tmp");
        fs::write(&temp, json)?;
        fs::rename(&temp, &target)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> (tempfile::TempDir, Layout) {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        (dir, layout)
    }

    #[test]
    fn a_new_library_has_no_protected_zones() {
        let (_dir, layout) = layout();
        assert!(ZoneRegistry::load(&layout).unwrap().entries().is_empty());
    }

    #[test]
    fn zones_get_random_folders_and_survive_a_reload() {
        let (_dir, layout) = layout();
        let mut registry = ZoneRegistry::default();
        let private = registry.add(&layout, ZoneKind::Private).unwrap().clone();
        let hidden = registry.add(&layout, ZoneKind::Hidden).unwrap().clone();
        assert_ne!(private.dir, hidden.dir);
        assert!(layout.zone_dir(&private.dir).is_dir() && layout.zone_dir(&hidden.dir).is_dir());

        let again = ZoneRegistry::load(&layout).unwrap();
        assert_eq!(again.find(ZoneKind::Private), Some(&private));
        assert_eq!(again.find(ZoneKind::Hidden), Some(&hidden));
        assert_eq!(again.entries().len(), 2);
    }

    #[test]
    fn the_file_carries_no_secret_and_no_name() {
        let (_dir, layout) = layout();
        let mut registry = ZoneRegistry::default();
        registry.add(&layout, ZoneKind::Private).unwrap();
        let text = fs::read_to_string(layout.zones_file()).unwrap();
        // Only the version, a kind and a random folder name.
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let object = value.as_object().unwrap();
        assert_eq!(object.len(), 2);
        let zone = &value["zones"][0];
        assert_eq!(zone.as_object().unwrap().len(), 2);
    }

    #[test]
    fn one_zone_of_each_kind_and_never_a_public_one() {
        let (_dir, layout) = layout();
        let mut registry = ZoneRegistry::default();
        registry.add(&layout, ZoneKind::Hidden).unwrap();
        assert!(matches!(registry.add(&layout, ZoneKind::Hidden), Err(Error::InvalidRequest)));
        assert!(matches!(registry.add(&layout, ZoneKind::Public), Err(Error::InvalidRequest)));
        assert_eq!(registry.entries().len(), 1);
    }

    #[test]
    fn a_registry_that_points_outside_the_library_is_refused() {
        let (_dir, layout) = layout();
        for dir in ["../escape", "..", "Public", "ABCDEF0123456789ABCDEF0123456789", "0123", "zone-public"] {
            let json = format!(r#"{{"version":1,"zones":[{{"kind":"private","dir":"{dir}"}}]}}"#);
            fs::write(layout.zones_file(), json).unwrap();
            assert!(matches!(ZoneRegistry::load(&layout), Err(Error::InvalidRequest)), "{dir}");
        }
    }

    #[test]
    fn a_repeated_kind_a_public_entry_and_garbage_are_refused() {
        let (_dir, layout) = layout();
        let a = new_id();
        let b = new_id();
        let twice = format!(r#"{{"version":1,"zones":[{{"kind":"private","dir":"{a}"}},{{"kind":"private","dir":"{b}"}}]}}"#);
        let public = format!(r#"{{"version":1,"zones":[{{"kind":"public","dir":"{a}"}}]}}"#);
        for text in [twice.as_str(), public.as_str(), "not json", ""] {
            fs::write(layout.zones_file(), text).unwrap();
            assert!(matches!(ZoneRegistry::load(&layout), Err(Error::InvalidRequest)));
        }
    }

    #[test]
    fn a_newer_registry_is_not_touched() {
        let (_dir, layout) = layout();
        fs::write(layout.zones_file(), r#"{"version":2,"zones":[]}"#).unwrap();
        assert!(matches!(ZoneRegistry::load(&layout), Err(Error::FormatTooNew)));
    }
}
