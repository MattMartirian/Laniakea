//! The list of protected zones (GDD 5.5).
//!
//! `zones.json` at the library root says which random folder holds the Private zone and which holds the
//! Hidden one. It holds no key, no name and no count. Naming the Hidden zone here reveals nothing, because
//! every library has one from its first run (docs/protected-zones.md, OD-16): what stays secret is what is
//! inside, and that is encrypted. The folders with a password of their own are listed too, all alike: how many there
//! are can be seen, which ones and in which zone cannot.

use std::fs;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::ids::new_id;
use crate::layout::Layout;
use crate::model::{VaultId, ZoneKind};
use crate::unindexed;

/// Version of this file. A newer one is refused (INV-D3).
const VERSION: u32 = 2;
/// What a library with no folder that has a password of its own is still written as, so that 0.1 can open it.
const BEFORE_VAULTS: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneEntry {
    pub kind: ZoneKind,
    /// The zone's folder name under the library root: 32 random hex digits.
    pub dir: String,
}

/// A folder with a password of its own (`vault.rs`), by the random name of its directory. Which folder it is, and where,
/// is not said here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultEntry {
    dir: String,
    /// The other one it is inside of, so that both go when that one is deleted for good. Absent when it is in none, or
    /// while it is on its way from one place to another.
    #[serde(default, rename = "in", skip_serializing_if = "Option::is_none")]
    within: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct File {
    version: u32,
    zones: Vec<ZoneEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    vaults: Vec<VaultEntry>,
}

/// The protected zones of one library. The Public zone is never listed: it is not a folder of its own.
#[derive(Debug, Default, Clone)]
pub struct ZoneRegistry {
    entries: Vec<ZoneEntry>,
    vaults: Vec<(VaultId, Option<VaultId>)>,
}

/// A folder name that is exactly what [`new_id`] makes. Anything else could point outside the library.
fn is_zone_dir(dir: &str) -> bool {
    VaultId::parse(dir).is_some()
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
            let known = matches!(entry.kind, ZoneKind::Private | ZoneKind::Hidden);
            if !known || repeated || !is_zone_dir(&entry.dir) {
                return Err(Error::InvalidRequest);
            }
            seen.push(entry.kind);
        }
        let vault = |entry: &VaultEntry| {
            let within = entry.within.as_deref().map(|dir| VaultId::parse(dir).ok_or(Error::InvalidRequest)).transpose()?;
            Ok((VaultId::parse(&entry.dir).ok_or(Error::InvalidRequest)?, within))
        };
        let vaults = file.vaults.iter().map(vault).collect::<Result<Vec<_>>>()?;
        Ok(Self { entries: file.zones, vaults })
    }

    /// Private and Hidden.
    pub fn entries(&self) -> &[ZoneEntry] {
        &self.entries
    }

    /// Keeps the directories of what was made before this was done out of the search index of the system.
    pub(crate) fn mark_unindexed(&self, layout: &Layout) {
        self.entries.iter().for_each(|entry| unindexed::mark(&layout.zone_dir(&entry.dir)));
        self.vaults().for_each(|id| unindexed::mark(&layout.zone_dir(&id.to_string())));
    }

    /// The folders with a password of their own.
    pub fn vaults(&self) -> impl Iterator<Item = VaultId> {
        self.vaults.iter().map(|(id, _)| *id)
    }

    /// The one a vault is inside of.
    pub(crate) fn within(&self, id: VaultId) -> Option<VaultId> {
        self.vaults.iter().find(|(known, _)| *known == id).and_then(|(_, within)| *within)
    }

    /// Everything that opens with a password.
    pub(crate) fn protected(&self) -> impl Iterator<Item = ZoneKind> {
        self.entries.iter().map(|entry| entry.kind).chain(self.vaults().map(ZoneKind::Vault))
    }

    /// Makes the directory of a new vault and records it.
    pub(crate) fn add_vault(&mut self, layout: &Layout, id: VaultId, within: Option<VaultId>) -> Result<()> {
        fs::create_dir(layout.zone_dir(&id.to_string()))?;
        unindexed::mark(&layout.zone_dir(&id.to_string()));
        self.vaults.push((id, within));
        self.save(layout).inspect_err(|_| drop(fs::remove_dir(layout.zone_dir(&id.to_string()))))
    }

    /// Records a vault whose directory is there already.
    pub(crate) fn adopt_vault(&mut self, layout: &Layout, id: VaultId, within: Option<VaultId>) -> Result<()> {
        self.vaults.retain(|(known, _)| *known != id);
        self.vaults.push((id, within));
        self.save(layout)
    }

    /// Writes down where some vaults are now. Those it does not know are ignored.
    pub(crate) fn place_vaults(&mut self, layout: &Layout, ids: &[VaultId], within: Option<VaultId>) -> Result<()> {
        let mut changed = false;
        for (_, place) in self.vaults.iter_mut().filter(|(id, _)| ids.contains(id)) {
            changed |= *place != within;
            *place = within;
        }
        if changed { self.save(layout) } else { Ok(()) }
    }

    /// Those vaults and every one inside them.
    pub(crate) fn with_inner(&self, ids: &[VaultId]) -> Vec<VaultId> {
        let mut found: Vec<VaultId> = ids.to_vec();
        let mut at = 0;
        while let Some(outer) = found.get(at).copied() {
            let inner: Vec<VaultId> = self.vaults.iter().filter(|(id, place)| *place == Some(outer) && !found.contains(id)).map(|(id, _)| *id).collect();
            found.extend(inner);
            at += 1;
        }
        found
    }

    pub(crate) fn forget_vaults(&mut self, layout: &Layout, ids: &[VaultId]) -> Result<()> {
        self.vaults.retain(|(id, _)| !ids.contains(id));
        self.save(layout)
    }

    /// The directory of anything that opens with a password, if it is on the list.
    pub fn dir_of(&self, kind: ZoneKind) -> Option<String> {
        match kind {
            ZoneKind::Vault(id) => self.vaults().any(|known| known == id).then(|| id.to_string()),
            _ => self.find(kind).map(|entry| entry.dir.clone()),
        }
    }

    pub fn find(&self, kind: ZoneKind) -> Option<&ZoneEntry> {
        self.entries.iter().find(|e| e.kind == kind)
    }

    /// Makes the folder of a new zone, with a random name, and records it. There is one zone of each kind.
    pub fn add(&mut self, layout: &Layout, kind: ZoneKind) -> Result<&ZoneEntry> {
        if !matches!(kind, ZoneKind::Private | ZoneKind::Hidden) || self.find(kind).is_some() {
            return Err(Error::InvalidRequest);
        }
        let dir = new_id();
        fs::create_dir(layout.zone_dir(&dir))?;
        unindexed::mark(&layout.zone_dir(&dir));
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

    /// The content of the list with just these zones, and every vault if `vaults`.
    pub(crate) fn file_of(&self, zones: &[ZoneEntry], vaults: bool) -> Vec<u8> {
        let entry = |(id, within): &(VaultId, Option<VaultId>)| VaultEntry { dir: id.to_string(), within: within.map(|w| w.to_string()) };
        let vaults: Vec<VaultEntry> = if vaults { self.vaults.iter().map(entry).collect() } else { Vec::new() };
        let version = if vaults.is_empty() { BEFORE_VAULTS } else { VERSION };
        serde_json::to_vec_pretty(&File { version, zones: zones.to_vec(), vaults }).expect("plain structs")
    }

    /// Writes the file to a temporary name and renames it, so a crash leaves the old one or the new one.
    fn save(&self, layout: &Layout) -> Result<()> {
        let json = self.file_of(&self.entries, true);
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
        fs::write(layout.zones_file(), r#"{"version":3,"zones":[]}"#).unwrap();
        assert!(matches!(ZoneRegistry::load(&layout), Err(Error::FormatTooNew)));
    }
}
