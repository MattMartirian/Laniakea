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
use laniakea_guardian::{Failure, Kdf, is_master_header, is_zone_header};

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

/// Why a zone did not open. The API answers all of them the same way (OD-16, INV-S6).
#[derive(Debug, PartialEq, Eq)]
pub enum UnlockError {
    /// No such zone, or no setup yet.
    NoZone,
    /// Neither the zone's own password nor the master password matched.
    WrongPassword,
    Guardian(ClientError),
    Core(String),
}

impl From<ClientError> for UnlockError {
    fn from(err: ClientError) -> Self {
        UnlockError::Guardian(err)
    }
}

/// Opens a protected zone with a password, in the guardian. The password may be the zone's own (when it has
/// one) or the master password. Returns the zone's id as the guardian knows it (hex), to lock it later.
///
/// With `master_allowed` off only the zone's own password counts (the "Unlock all" path is separate).
///
/// The master key is forgotten again as soon as the zone is open: only the zone's key stays in memory.
pub fn unlock_zone(
    guardian: &GuardianClient,
    layout: &Layout,
    kind: ZoneKind,
    password: &[u8],
    master_allowed: bool,
) -> Result<String, UnlockError> {
    let registry = ZoneRegistry::load(layout).map_err(|e| UnlockError::Core(e.to_string()))?;
    let entry = registry.find(kind).ok_or(UnlockError::NoZone)?;
    let zone_header = load_header(&layout.zone_header(&entry.dir), is_zone_header).map_err(|e| UnlockError::Core(e.to_string()))?;
    match guardian.unlock(&zone_header, password) {
        Ok(zone) => return Ok(zone),
        Err(ClientError::Refused(Failure::WrongPassword)) => {}
        Err(other) => return Err(other.into()),
    }
    if !master_allowed {
        return Err(UnlockError::WrongPassword);
    }
    let master_header = load_header(&layout.master_header(), is_master_header).map_err(|e| UnlockError::Core(e.to_string()))?;
    match guardian.unlock_master(&master_header, password) {
        Ok(_) => {}
        Err(ClientError::Refused(Failure::WrongPassword)) => return Err(UnlockError::WrongPassword),
        Err(other) => return Err(other.into()),
    }
    let opened = guardian.unlock_with_master(&zone_header);
    let _ = guardian.lock_master();
    Ok(opened?)
}

/// Seals and opens a zone's files with the key guardian. The zone's guardian id comes from the unlock that
/// made it available; a zone that is not unlocked has none, which reads as locked.
pub struct GuardianSealer(pub std::sync::Arc<crate::state::State>);

impl GuardianSealer {
    fn zone(&self, kind: ZoneKind) -> laniakea_core::Result<String> {
        self.0.zone_ids.lock().unwrap_or_else(|p| p.into_inner()).get(&kind).cloned().ok_or(laniakea_core::Error::Locked)
    }
}

fn sealed_error(err: ClientError) -> laniakea_core::Error {
    use laniakea_core::Error;
    match err {
        ClientError::Refused(Failure::Locked) => Error::Locked,
        ClientError::Refused(Failure::Corrupt) => Error::VerifyFailed,
        ClientError::Refused(_) => Error::InvalidRequest,
        _ => Error::WorkerUnavailable,
    }
}

fn stream(s: laniakea_core::SealStream) -> laniakea_guardian::Stream {
    match s {
        laniakea_core::SealStream::Content => laniakea_guardian::Stream::Content,
        laniakea_core::SealStream::Thumbnail => laniakea_guardian::Stream::Thumbnail,
    }
}

impl laniakea_core::Sealer for GuardianSealer {
    fn new_file_key(&self, zone: ZoneKind, file: &str) -> laniakea_core::Result<Vec<u8>> {
        self.0.guardian.new_file_key(&self.zone(zone)?, file).map_err(sealed_error)
    }

    fn seal(&self, zone: ZoneKind, file: &str, s: laniakea_core::SealStream, key: &[u8], plain: &[u8]) -> laniakea_core::Result<Vec<u8>> {
        self.0.guardian.seal(&self.zone(zone)?, file, stream(s), key, plain).map_err(sealed_error)
    }

    fn open(&self, zone: ZoneKind, file: &str, s: laniakea_core::SealStream, key: &[u8], container: &[u8]) -> laniakea_core::Result<Vec<u8>> {
        self.0.guardian.open(&self.zone(zone)?, file, stream(s), key, container).map_err(sealed_error)
    }
}

/// Opens the zone's encrypted index in the library with the key the guardian derives. The key is wiped when
/// this returns. If the index will not open the zone is locked again, so nothing is half open.
pub fn open_index(guardian: &GuardianClient, library: &laniakea_core::Library, kind: ZoneKind, zone_id: &str) -> bool {
    let opened = guardian.index_key(zone_id).ok().is_some_and(|key| library.open_zone(kind, &key).is_ok());
    if !opened {
        let _ = guardian.lock(zone_id);
    }
    opened
}

/// "Unlock all": the master password opens every protected zone. Returns each zone's kind and guardian id.
/// The master key is forgotten again right after.
pub fn unlock_all(guardian: &GuardianClient, layout: &Layout, password: &[u8]) -> Result<Vec<(ZoneKind, String)>, UnlockError> {
    let registry = ZoneRegistry::load(layout).map_err(|e| UnlockError::Core(e.to_string()))?;
    if registry.entries().is_empty() {
        return Err(UnlockError::NoZone);
    }
    let master_header = load_header(&layout.master_header(), is_master_header).map_err(|e| UnlockError::Core(e.to_string()))?;
    match guardian.unlock_master(&master_header, password) {
        Ok(_) => {}
        Err(ClientError::Refused(Failure::WrongPassword)) => return Err(UnlockError::WrongPassword),
        Err(other) => return Err(other.into()),
    }
    let opened = (|| {
        let mut opened = Vec::new();
        for entry in registry.entries() {
            let header = load_header(&layout.zone_header(&entry.dir), is_zone_header).map_err(|e| UnlockError::Core(e.to_string()))?;
            opened.push((entry.kind, guardian.unlock_with_master(&header)?));
        }
        Ok(opened)
    })();
    let _ = guardian.lock_master();
    opened
}

/// Changes the master password. The old one is checked by the guardian; only the master header is rewritten,
/// so no zone is touched (INV-D6). Anything already open stays open.
pub fn change_master_password(guardian: &GuardianClient, layout: &Layout, old: &[u8], new: &[u8], kdf: Kdf) -> Result<(), UnlockError> {
    let header = load_header(&layout.master_header(), is_master_header).map_err(|e| UnlockError::Core(e.to_string()))?;
    let changed = match guardian.change_master_password(&header, old, new, kdf) {
        Ok(bytes) => bytes,
        Err(ClientError::Refused(Failure::WrongPassword)) => return Err(UnlockError::WrongPassword),
        Err(other) => return Err(other.into()),
    };
    store_header(&layout.master_header(), &changed).map_err(|e| UnlockError::Core(e.to_string()))
}

/// Gives a zone its own password (`Some`) or takes it away (`None`, so only the master opens it). `current` is
/// the zone's own password or the master password. Only the zone header is rewritten, never its content.
pub fn change_zone_password(
    guardian: &GuardianClient,
    layout: &Layout,
    kind: ZoneKind,
    current: &[u8],
    new: Option<&[u8]>,
    kdf: Kdf,
) -> Result<(), UnlockError> {
    let registry = ZoneRegistry::load(layout).map_err(|e| UnlockError::Core(e.to_string()))?;
    let entry = registry.find(kind).ok_or(UnlockError::NoZone)?;
    let path = layout.zone_header(&entry.dir);
    let zone_header = load_header(&path, is_zone_header).map_err(|e| UnlockError::Core(e.to_string()))?;
    let master_header = load_header(&layout.master_header(), is_master_header).map_err(|e| UnlockError::Core(e.to_string()))?;
    let changed = match guardian.change_zone_password(&zone_header, Some(&master_header), current, new.unwrap_or(&[]), new.map(|_| kdf)) {
        Ok(bytes) => bytes,
        Err(ClientError::Refused(Failure::WrongPassword)) => return Err(UnlockError::WrongPassword),
        Err(other) => return Err(other.into()),
    };
    store_header(&path, &changed).map_err(|e| UnlockError::Core(e.to_string()))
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
    fn a_zone_opens_with_its_own_password_or_the_master_and_with_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let guardian = guardian();
        setup(&guardian, &layout, b"master", None, Some(b"own"), FLOOR).unwrap();

        // Private has only the master.
        assert!(unlock_zone(&guardian, &layout, ZoneKind::Private, b"master", true).is_ok());
        assert_eq!(unlock_zone(&guardian, &layout, ZoneKind::Private, b"own", true), Err(UnlockError::WrongPassword));
        assert_eq!(unlock_zone(&guardian, &layout, ZoneKind::Private, b"", true), Err(UnlockError::WrongPassword));
        // Hidden opens with its own password and, as well, with the master.
        assert!(unlock_zone(&guardian, &layout, ZoneKind::Hidden, b"own", true).is_ok());
        assert!(unlock_zone(&guardian, &layout, ZoneKind::Hidden, b"master", true).is_ok());
        assert_eq!(unlock_zone(&guardian, &layout, ZoneKind::Hidden, b"Own", true), Err(UnlockError::WrongPassword));
    }

    #[test]
    fn with_the_master_switched_off_a_single_zone_needs_its_own_password() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let guardian = guardian();
        setup(&guardian, &layout, b"master", None, Some(b"own"), FLOOR).unwrap();
        // Private has no password of its own, so on its own it cannot be opened at all.
        assert_eq!(unlock_zone(&guardian, &layout, ZoneKind::Private, b"master", false), Err(UnlockError::WrongPassword));
        assert_eq!(unlock_zone(&guardian, &layout, ZoneKind::Hidden, b"master", false), Err(UnlockError::WrongPassword));
        assert!(unlock_zone(&guardian, &layout, ZoneKind::Hidden, b"own", false).is_ok());
    }

    #[test]
    fn unlock_all_takes_the_master_password_and_opens_every_zone() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let guardian = guardian();
        setup(&guardian, &layout, b"master", None, Some(b"own"), FLOOR).unwrap();
        assert_eq!(unlock_all(&guardian, &layout, b"own"), Err(UnlockError::WrongPassword));
        let opened = unlock_all(&guardian, &layout, b"master").unwrap();
        let kinds: Vec<ZoneKind> = opened.iter().map(|(k, _)| *k).collect();
        assert_eq!(kinds, [ZoneKind::Private, ZoneKind::Hidden]);
        for (_, id) in &opened {
            assert!(guardian.index_key(id).is_ok());
        }
        assert_eq!(guardian.create_zone(None), Err(ClientError::Refused(Failure::Locked)), "the master key is gone again");
    }

    #[test]
    fn an_open_zone_has_its_key_in_the_guardian_and_the_master_key_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let guardian = guardian();
        setup(&guardian, &layout, b"m", None, None, FLOOR).unwrap();
        let zone = unlock_zone(&guardian, &layout, ZoneKind::Private, b"m", true).unwrap();
        assert!(guardian.index_key(&zone).is_ok());
        // The master key was forgotten: no new zone can be made without the password again.
        assert_eq!(guardian.create_zone(None), Err(ClientError::Refused(Failure::Locked)));
        guardian.lock(&zone).unwrap();
        assert_eq!(guardian.index_key(&zone), Err(ClientError::Refused(Failure::Locked)));
    }

    #[test]
    fn an_unknown_zone_or_a_library_without_setup_does_not_open() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        assert_eq!(unlock_zone(&guardian(), &layout, ZoneKind::Hidden, b"x", true), Err(UnlockError::NoZone));
    }

    #[test]
    fn a_damaged_zone_header_opens_from_its_copy() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let guardian = guardian();
        setup(&guardian, &layout, b"m", None, None, FLOOR).unwrap();
        let registry = ZoneRegistry::load(&layout).unwrap();
        fs::write(layout.zone_header(&registry.find(ZoneKind::Private).unwrap().dir), b"damaged").unwrap();
        assert!(unlock_zone(&guardian, &layout, ZoneKind::Private, b"m", true).is_ok());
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

    fn ready() -> (tempfile::TempDir, Layout, GuardianClient) {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let guardian = guardian();
        setup(&guardian, &layout, b"master pw", None, None, FLOOR).unwrap();
        (dir, layout, guardian)
    }

    #[test]
    fn the_master_password_changes_and_each_zone_still_opens_with_the_new_one() {
        let (_dir, layout, guardian) = ready();
        change_master_password(&guardian, &layout, b"master pw", b"brand new", FLOOR).unwrap();
        assert_eq!(unlock_all(&guardian, &layout, b"master pw").unwrap_err(), UnlockError::WrongPassword);
        assert_eq!(unlock_all(&guardian, &layout, b"brand new").unwrap().len(), 2);
        assert_eq!(change_master_password(&guardian, &layout, b"master pw", b"x", FLOOR).unwrap_err(), UnlockError::WrongPassword);
    }

    #[test]
    fn a_zone_takes_an_own_password_then_gives_it_up_and_every_step_is_checked() {
        let (_dir, layout, guardian) = ready();
        assert_eq!(change_zone_password(&guardian, &layout, ZoneKind::Private, b"nope", Some(b"own"), FLOOR).unwrap_err(), UnlockError::WrongPassword);
        change_zone_password(&guardian, &layout, ZoneKind::Private, b"master pw", Some(b"own"), FLOOR).unwrap();
        assert!(unlock_zone(&guardian, &layout, ZoneKind::Private, b"own", false).is_ok());
        assert!(unlock_zone(&guardian, &layout, ZoneKind::Private, b"master pw", false).is_err(), "master-only switch");
        change_zone_password(&guardian, &layout, ZoneKind::Private, b"own", None, FLOOR).unwrap();
        assert_eq!(unlock_zone(&guardian, &layout, ZoneKind::Private, b"own", false).unwrap_err(), UnlockError::WrongPassword);
        assert!(unlock_zone(&guardian, &layout, ZoneKind::Private, b"master pw", true).is_ok());
    }
}
