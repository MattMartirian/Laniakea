//! Opening and closing the encrypted index of a protected zone (docs/protected-zones.md, step 4).
//!
//! The key comes from the key guardian and is only used here to open the SQLCipher database; this module
//! keeps no copy. An open zone is a connection in `Library::zones`, a locked zone is the absence of one.

use crate::db;
use crate::error::{Error, Result};
use crate::ids::root_id;
use crate::library::Library;
use crate::model::ZoneKind;

impl Library {
    /// Opens the encrypted index of a protected zone with its raw index key. Opening a zone that is
    /// already open keeps the connection it has.
    pub fn open_zone(&self, kind: ZoneKind, index_key: &[u8]) -> Result<()> {
        if kind == ZoneKind::Public {
            return Err(Error::InvalidRequest);
        }
        if self.is_zone_open(kind) {
            return Ok(());
        }
        if let ZoneKind::Vault(id) = kind {
            // Only from the folder it belongs to, whose own zone has to be open.
            self.vault_home(id).ok_or(Error::NotFound)?;
        }
        let conn = db::open_zone(&self.layout.zone_index(&self.zone_dir_name(kind)?), index_key, &root_id(kind))?;
        self.zones.write().unwrap_or_else(|p| p.into_inner()).entry(kind).or_insert(std::sync::Mutex::new(conn));
        let _ = self.recover_transfers(kind);
        let _ = self.settle_vaults(kind);
        let _ = self.clear_leftovers(kind);
        // Whatever has waited out its 30 days in this zone's trash goes now that it can be reached.
        // Not while a backup holds the files still: opening would wait for all of it, and the next opening does it.
        if self.files_are_free() {
            let _ = self.purge_zone_trash(kind);
        }
        Ok(())
    }

    /// Closes a zone's index, and those of the folders in it that have a password of their own. The connections are
    /// dropped, so nothing of the zone stays readable here.
    pub fn close_zone(&self, kind: ZoneKind) {
        let inner = self.open_vaults_in(kind);
        self.zones.write().unwrap_or_else(|p| p.into_inner()).retain(|zone, _| *zone != kind && !inner.contains(zone));
        self.unsettle();
    }

    pub fn is_zone_open(&self, kind: ZoneKind) -> bool {
        self.zones.read().unwrap_or_else(|p| p.into_inner()).contains_key(&kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Layout;
    use crate::zones::ZoneRegistry;

    const KEY: [u8; 32] = [3; 32];

    fn library_with_zone(kind: ZoneKind) -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open_with(dir.path(), Box::new(crate::InProcessDecoder)).unwrap();
        let layout = Layout::new(dir.path());
        ZoneRegistry::load(&layout).unwrap().add(&layout, kind).unwrap();
        (dir, library)
    }

    #[test]
    fn a_zone_opens_with_its_key_and_closes_to_nothing() {
        let (_dir, library) = library_with_zone(ZoneKind::Private);
        assert!(!library.is_zone_open(ZoneKind::Private));
        library.open_zone(ZoneKind::Private, &KEY).unwrap();
        assert!(library.is_zone_open(ZoneKind::Private));
        // Opening again is harmless.
        library.open_zone(ZoneKind::Private, &KEY).unwrap();
        library.close_zone(ZoneKind::Private);
        assert!(!library.is_zone_open(ZoneKind::Private));
    }

    #[test]
    fn the_wrong_key_does_not_open_it_and_leaves_it_closed() {
        let (_dir, library) = library_with_zone(ZoneKind::Hidden);
        library.open_zone(ZoneKind::Hidden, &KEY).unwrap();
        library.close_zone(ZoneKind::Hidden);
        assert!(matches!(library.open_zone(ZoneKind::Hidden, &[4; 32]), Err(Error::Locked)));
        assert!(!library.is_zone_open(ZoneKind::Hidden));
        library.open_zone(ZoneKind::Hidden, &KEY).unwrap();
    }

    #[test]
    fn public_and_unregistered_zones_cannot_be_opened_this_way() {
        let (_dir, library) = library_with_zone(ZoneKind::Private);
        assert!(matches!(library.open_zone(ZoneKind::Public, &KEY), Err(Error::InvalidRequest)));
        assert!(matches!(library.open_zone(ZoneKind::Hidden, &KEY), Err(Error::NotFound)));
    }

    #[test]
    fn the_zone_folder_holds_no_readable_index_while_open_or_closed() {
        let (dir, library) = library_with_zone(ZoneKind::Private);
        library.open_zone(ZoneKind::Private, &KEY).unwrap();
        let zone = ZoneRegistry::load(&Layout::new(dir.path())).unwrap().find(ZoneKind::Private).unwrap().dir.clone();
        library.close_zone(ZoneKind::Private);
        let bytes = std::fs::read(Layout::new(dir.path()).zone_index(&zone)).unwrap();
        assert!(!bytes.starts_with(b"SQLite format 3"));
    }
}
