//! First-run setup of the protected zones (docs/protected-zones.md, step 2).
//!
//! The service orchestrates and the key guardian does the cryptography: the master password and any zone
//! password go to the guardian once, as a payload, and never stay here (INV-S4). What this module writes is
//! the headers the guardian hands back, and the zone list.

// Not called from the API yet: step 3 of the plan wires it in. The tests below exercise all of it.
#![allow(dead_code)]

use std::fs;

use laniakea_core::{Error as CoreError, Layout, ZoneKind, ZoneRegistry, load_header, store_header};
use laniakea_guardian::client::{ClientError, GuardianClient};
use laniakea_guardian::{Kdf, is_master_header};

/// Why a setup did not finish.
#[derive(Debug, PartialEq, Eq)]
pub enum SetupError {
    /// The library already has a master password. Nothing was changed.
    AlreadySetUp,
    Guardian(ClientError),
    Core(String),
}

impl From<ClientError> for SetupError {
    fn from(err: ClientError) -> Self {
        SetupError::Guardian(err)
    }
}

impl From<CoreError> for SetupError {
    fn from(err: CoreError) -> Self {
        // Core errors carry codes only (INV-S15), so the text is safe to keep.
        SetupError::Core(err.to_string())
    }
}

/// Argon2id cost for new password slots until calibration on the user's machine exists: 256 MiB, 4 lanes.
pub const DEFAULT_KDF: Kdf = Kdf { m_kib: 256 * 1024, t: 3, p: 4 };

/// True once the library has its master header (or the copy of it). It is the last file setup writes, so
/// its presence means setup finished.
pub fn is_set_up(layout: &Layout) -> bool {
    load_header(&layout.master_header(), is_master_header).is_ok()
}

/// Drops what an interrupted setup left behind. Without a master header nothing could ever be unlocked, so
/// whatever zone folders exist hold no user data.
fn discard_unfinished(layout: &Layout) {
    if let Ok(registry) = ZoneRegistry::load(layout) {
        for entry in registry.entries() {
            let _ = fs::remove_dir_all(layout.zone_dir(&entry.dir));
        }
    }
    let _ = fs::remove_file(layout.zones_file());
}

/// Makes the master key from the user's master password and the Private and Hidden zones.
///
/// A zone opens with its own password when one is given and with the master otherwise. Everything is made
/// first and the master header is written last, so a crash midway leaves a library that is simply not set
/// up yet. Everything is locked at the end.
pub fn setup(
    guardian: &GuardianClient,
    layout: &Layout,
    master_password: &[u8],
    private_password: Option<&[u8]>,
    hidden_password: Option<&[u8]>,
    kdf: Kdf,
) -> Result<(), SetupError> {
    if is_set_up(layout) {
        return Err(SetupError::AlreadySetUp);
    }
    discard_unfinished(layout);
    let result = (|| {
        let master_header = guardian.create_master(master_password, kdf)?;
        let mut registry = ZoneRegistry::default();
        for (kind, own) in [(ZoneKind::Private, private_password), (ZoneKind::Hidden, hidden_password)] {
            let dir = registry.add(layout, kind)?.dir.clone();
            let (_zone, header) = guardian.create_zone(own.map(|password| (password, kdf)))?;
            store_header(&layout.zone_header(&dir), &header)?;
        }
        store_header(&layout.master_header(), &master_header)?;
        Ok(())
    })();
    // Locked either way: setup never leaves a key open, and a failure leaves nothing to resume.
    let _ = guardian.lock_all();
    if result.is_err() {
        discard_unfinished(layout);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use laniakea_crypto::master::MasterHeader;
    use laniakea_crypto::password::KdfParams;
    use laniakea_crypto::zone::ZoneHeader;
    use laniakea_guardian::client::find_guardian;
    use std::time::Duration;

    const FLOOR: Kdf = Kdf { m_kib: KdfParams::MIN.m_kib, t: KdfParams::MIN.t, p: KdfParams::MIN.p };

    fn guardian() -> GuardianClient {
        let program = find_guardian();
        assert!(program.is_file(), "build the guardian first: cargo build -p laniakea-guardian");
        GuardianClient::new(&program, Duration::from_secs(120))
    }

    fn zone_header(layout: &Layout, registry: &ZoneRegistry, kind: ZoneKind) -> ZoneHeader {
        let dir = &registry.find(kind).unwrap().dir;
        let bytes = load_header(&layout.zone_header(dir), laniakea_guardian::is_zone_header).unwrap();
        ZoneHeader::decode(&bytes).unwrap()
    }

    #[test]
    fn setup_makes_the_master_and_both_zones_and_each_opens_as_chosen() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        assert!(!is_set_up(&layout));
        setup(&guardian(), &layout, b"master", None, Some(b"own"), FLOOR).unwrap();
        assert!(is_set_up(&layout));

        let master_bytes = load_header(&layout.master_header(), is_master_header).unwrap();
        let master = MasterHeader::decode(&master_bytes).unwrap().unlock(b"master").unwrap();
        let registry = ZoneRegistry::load(&layout).unwrap();
        assert_eq!(registry.entries().len(), 2);

        // Private has no password of its own: only the master opens it.
        let private = zone_header(&layout, &registry, ZoneKind::Private);
        assert!(private.unlock_with_master(&master).is_ok());
        assert!(private.password_params().is_none());
        // Hidden opens with its own password, and with the master too.
        let hidden = zone_header(&layout, &registry, ZoneKind::Hidden);
        assert!(hidden.unlock_with_password(b"own").is_ok());
        assert!(hidden.unlock_with_master(&master).is_ok());
    }

    #[test]
    fn nothing_on_disk_holds_a_password_and_every_header_has_a_copy() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        setup(&guardian(), &layout, b"canary-master-password", Some(b"canary-private-password"), None, FLOOR).unwrap();

        fn walk(path: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
            for entry in fs::read_dir(path).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() { walk(&path, files) } else { files.push(path) }
            }
        }
        let mut files = Vec::new();
        walk(dir.path(), &mut files);
        for file in &files {
            let bytes = fs::read(file).unwrap();
            for secret in [&b"canary-master"[..], b"canary-private"] {
                assert!(!bytes.windows(secret.len()).any(|w| w == secret), "{}", file.display());
            }
        }
        // master.hdr, zones.json, and per zone the header and its copy.
        assert_eq!(files.len(), 2 + 1 + 2 + 2);
        assert!(layout.master_header().is_file() && fs::metadata(layout.master_header().with_extension("hdr.bak")).is_ok());
    }

    #[test]
    fn a_second_setup_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let guardian = guardian();
        setup(&guardian, &layout, b"one", None, None, FLOOR).unwrap();
        let before = fs::read(layout.master_header()).unwrap();
        assert_eq!(setup(&guardian, &layout, b"two", None, None, FLOOR), Err(SetupError::AlreadySetUp));
        assert_eq!(fs::read(layout.master_header()).unwrap(), before);
    }

    #[test]
    fn an_interrupted_setup_is_cleaned_up_and_can_be_redone() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        // A crash after the zones were made but before the master header was written.
        let mut registry = ZoneRegistry::default();
        let leftover = registry.add(&layout, ZoneKind::Private).unwrap().dir.clone();
        fs::write(layout.zone_header(&leftover), b"half done").unwrap();
        assert!(!is_set_up(&layout));

        setup(&guardian(), &layout, b"master", None, None, FLOOR).unwrap();
        assert!(!layout.zone_dir(&leftover).exists());
        assert_eq!(ZoneRegistry::load(&layout).unwrap().entries().len(), 2);
    }

    #[test]
    fn a_failed_setup_leaves_no_zone_folders_and_no_locked_state_to_resume() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let cheap = Kdf { m_kib: 1024, t: 1, p: 1 };
        assert!(matches!(setup(&guardian(), &layout, b"pw", None, None, cheap), Err(SetupError::Guardian(_))));
        assert!(!is_set_up(&layout));
        assert!(fs::read_dir(dir.path()).unwrap().next().is_none());
    }
}
