//! First-run setup of the protected zones (docs/protected-zones.md, step 2).
//!
//! The service orchestrates and the key guardian does the cryptography: the master password and any zone
//! password go to the guardian once, as a payload, and never stay here (INV-S4). What this module writes is
//! the headers the guardian hands back, and the zone list.

use std::fs;
use std::path::PathBuf;

use laniakea_core::{Error as CoreError, Layout, Library, ZoneKind, ZoneRegistry, load_header, store_header};
use laniakea_guardian::client::{ClientError, GuardianClient};
use laniakea_guardian::{Failure, Kdf, has_own_password, is_master_header, is_zone_header};

use crate::state::State;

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

impl From<CoreError> for UnlockError {
    fn from(err: CoreError) -> Self {
        UnlockError::Core(err.to_string())
    }
}

impl From<ClientError> for UnlockError {
    fn from(err: ClientError) -> Self {
        UnlockError::Guardian(err)
    }
}

/// The header of a zone, or of a folder with a password of its own, and where it is.
fn zone_header(layout: &Layout, kind: ZoneKind) -> Result<(PathBuf, Vec<u8>), UnlockError> {
    let dir = ZoneRegistry::load(layout)?.dir_of(kind).ok_or(UnlockError::NoZone)?;
    let path = layout.zone_header(&dir);
    let header = load_header(&path, is_zone_header)?;
    Ok((path, header))
}

/// Runs `work` with the master key open in the guardian, and forgets it again whatever happens.
fn with_master<T>(guardian: &GuardianClient, layout: &Layout, password: &[u8], work: impl FnOnce() -> Result<T, UnlockError>) -> Result<T, UnlockError> {
    let header = load_header(&layout.master_header(), is_master_header)?;
    match guardian.unlock_master(&header, password) {
        Ok(_) => {}
        Err(ClientError::Refused(Failure::WrongPassword)) => return Err(UnlockError::WrongPassword),
        Err(other) => return Err(other.into()),
    }
    let done = work();
    let _ = guardian.lock_master();
    done
}

/// Opens a protected zone with a password, in the guardian. The password may be the zone's own (when it has
/// one) or the master password. Returns the zone's id as the guardian knows it (hex), to lock it later.
///
/// With `master_allowed` off only the zone's own password counts (the "Unlock all" path is separate).
///
/// The master key is forgotten again as soon as the zone is open: only the zone's key stays in memory.
///
/// A failure costs the same whatever was wrong: the passwords there were not to check are made up for.
pub fn unlock_zone(guardian: &GuardianClient, layout: &Layout, kind: ZoneKind, password: &[u8], master_allowed: bool) -> Result<String, UnlockError> {
    let mut checked = 0;
    let done = try_unlock_zone(guardian, layout, kind, password, master_allowed, &mut checked);
    if done.is_err() {
        make_up(guardian, password, checked);
    }
    done
}

/// How many passwords a failed unlock checks: the zone's own and the master one. Each takes a good part of a second on a
/// slow computer, so a fixed wait alone does not hide how many there were (INV-S6).
const CHECKS: usize = 2;

/// Does the work of the checks that a failed unlock did not get to do.
pub fn make_up(guardian: &GuardianClient, password: &[u8], checked: usize) {
    for _ in checked..CHECKS {
        let _ = guardian.spend(password, DEFAULT_KDF);
    }
}

fn try_unlock_zone(
    guardian: &GuardianClient,
    layout: &Layout,
    kind: ZoneKind,
    password: &[u8],
    master_allowed: bool,
    checked: &mut usize,
) -> Result<String, UnlockError> {
    let (_, zone_header) = zone_header(layout, kind)?;
    *checked += usize::from(has_own_password(&zone_header));
    match guardian.unlock(&zone_header, password) {
        Ok(zone) => return Ok(zone),
        Err(ClientError::Refused(Failure::WrongPassword)) => {}
        Err(other) => return Err(other.into()),
    }
    if !master_allowed {
        return Err(UnlockError::WrongPassword);
    }
    *checked += 1;
    with_master(guardian, layout, password, || Ok(guardian.unlock_with_master(&zone_header)?))
}

/// Seals and opens a zone's files with the key guardian. The zone's guardian id comes from the unlock that
/// made it available; a zone that is not unlocked has none, which reads as locked.
pub struct GuardianSealer(pub std::sync::Arc<crate::state::State>);

/// The same, for zones opened for one job only, which no session knows about: while a backup joins the library, those of
/// both.
pub struct JobSealer<'a> {
    pub guardian: &'a GuardianClient,
    pub zones: Vec<(ZoneKind, String)>,
}

impl JobSealer<'_> {
    fn zone(&self, kind: ZoneKind) -> laniakea_core::Result<&str> {
        self.zones.iter().find(|(zone, _)| *zone == kind).map(|(_, id)| id.as_str()).ok_or(laniakea_core::Error::Locked)
    }
}

impl laniakea_core::Sealer for JobSealer<'_> {
    fn new_file_key(&self, zone: ZoneKind, file: &str) -> laniakea_core::Result<Vec<u8>> {
        self.guardian.new_file_key(self.zone(zone)?, file).map_err(sealed_error)
    }

    fn rewrap(&self, zone: ZoneKind, to: ZoneKind, file: &str, key: &[u8]) -> laniakea_core::Result<Vec<u8>> {
        self.guardian.rewrap(self.zone(zone)?, self.zone(to)?, file, key).map_err(sealed_error)
    }

    fn seal(&self, zone: ZoneKind, file: &str, s: laniakea_core::SealStream, key: &[u8], plain: &[u8]) -> laniakea_core::Result<Vec<u8>> {
        self.guardian.seal(self.zone(zone)?, file, stream(s), key, plain).map_err(sealed_error)
    }

    fn open(&self, zone: ZoneKind, file: &str, s: laniakea_core::SealStream, key: &[u8], container: &[u8]) -> laniakea_core::Result<Vec<u8>> {
        self.guardian.open(self.zone(zone)?, file, stream(s), key, container).map_err(sealed_error)
    }

    fn begin_seal(&self, zone: ZoneKind, file: &str, key: &[u8]) -> laniakea_core::Result<Box<dyn laniakea_core::Sealing + '_>> {
        Ok(Box::new(ServiceSealing(self.guardian.begin_seal(self.zone(zone)?, file, key).map_err(sealed_error)?)))
    }

    fn open_blocks(&self, zone: ZoneKind, file: &str, key: &[u8], part: laniakea_core::SealedPart<'_>) -> laniakea_core::Result<Vec<u8>> {
        self.guardian.open_blocks(self.zone(zone)?, file, key, part).map_err(sealed_error)
    }
}

struct ServiceSealing<'a>(laniakea_guardian::client::Sealing<'a>);

impl laniakea_core::Sealing for ServiceSealing<'_> {
    fn write(&mut self, plain: &[u8]) -> laniakea_core::Result<Vec<u8>> {
        self.0.write(plain).map_err(sealed_error)
    }

    fn finish(self: Box<Self>) -> laniakea_core::Result<Vec<u8>> {
        self.0.finish().map_err(sealed_error)
    }
}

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

    fn rewrap(&self, zone: ZoneKind, to: ZoneKind, file: &str, key: &[u8]) -> laniakea_core::Result<Vec<u8>> {
        self.0.guardian.rewrap(&self.zone(zone)?, &self.zone(to)?, file, key).map_err(sealed_error)
    }

    fn seal(&self, zone: ZoneKind, file: &str, s: laniakea_core::SealStream, key: &[u8], plain: &[u8]) -> laniakea_core::Result<Vec<u8>> {
        self.0.guardian.seal(&self.zone(zone)?, file, stream(s), key, plain).map_err(sealed_error)
    }

    fn open(&self, zone: ZoneKind, file: &str, s: laniakea_core::SealStream, key: &[u8], container: &[u8]) -> laniakea_core::Result<Vec<u8>> {
        self.0.guardian.open(&self.zone(zone)?, file, stream(s), key, container).map_err(sealed_error)
    }

    fn begin_seal(&self, zone: ZoneKind, file: &str, key: &[u8]) -> laniakea_core::Result<Box<dyn laniakea_core::Sealing + '_>> {
        Ok(Box::new(ServiceSealing(self.0.guardian.begin_seal(&self.zone(zone)?, file, key).map_err(sealed_error)?)))
    }

    fn open_blocks(&self, zone: ZoneKind, file: &str, key: &[u8], part: laniakea_core::SealedPart<'_>) -> laniakea_core::Result<Vec<u8>> {
        self.0.guardian.open_blocks(&self.zone(zone)?, file, key, part).map_err(sealed_error)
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

/// "Unlock all": the master password opens every protected zone and every folder with a password of its own, with their
/// indexes. `opened` gets the guardian id of each as it opens, so whoever called can undo it if a zone fails.
///
/// A folder that does not open is left locked and the rest goes on: one that is damaged must not keep the others away.
/// The master key is forgotten again right after.
pub fn unlock_all(guardian: &GuardianClient, library: &Library, password: &[u8], opened: &mut Vec<(ZoneKind, String)>) -> Result<(), UnlockError> {
    let layout = Layout::new(library.root());
    let registry = ZoneRegistry::load(&layout)?;
    if registry.entries().is_empty() {
        return Err(UnlockError::NoZone);
    }
    with_master(guardian, &layout, password, || {
        let open = |kind| {
            let id = guardian.unlock_with_master(&zone_header(&layout, kind)?.1)?;
            if open_index(guardian, library, kind, &id) { Ok((kind, id)) } else { Err(UnlockError::Core("database".to_owned())) }
        };
        for entry in registry.entries() {
            opened.push(open(entry.kind)?);
        }
        // Those inside others wait for theirs. What is in the trash, or whose zone did not open, has no place and stays.
        let mut waiting: Vec<_> = registry.vaults().collect();
        loop {
            let (ready, later): (Vec<_>, Vec<_>) = waiting.into_iter().partition(|id| library.has_vault(*id));
            if ready.is_empty() {
                return Ok(());
            }
            opened.extend(ready.into_iter().filter_map(|id| open(ZoneKind::Vault(id)).ok()));
            waiting = later;
        }
    })
}

/// The first step to give a folder a password of its own: its key, wrapped by that password and by the master one, which
/// is checked. Returns the id the guardian knows it by, open there, and its header.
pub fn create_vault(guardian: &GuardianClient, layout: &Layout, master_password: &[u8], own: &[u8], kdf: Kdf) -> Result<(String, Vec<u8>), UnlockError> {
    with_master(guardian, layout, master_password, || Ok(guardian.create_zone(Some((own, kdf)))?))
}

/// Locks in the guardian, and in every session, the folders with a password that are not open in the library any more:
/// they were deleted, or are folders like any other now.
pub fn lock_gone_vaults(state: &State, library: &Library) {
    let gone: Vec<(ZoneKind, String)> = {
        let mut ids = state.zone_ids.lock().unwrap_or_else(|p| p.into_inner());
        ids.extract_if(|kind, _| matches!(kind, ZoneKind::Vault(_)) && !library.is_zone_open(*kind)).collect()
    };
    for (zone, id) in gone {
        state.open_zones.forget(zone);
        let _ = state.guardian.lock(&id);
    }
}

/// Changes the master password. The old one is checked by the guardian; only the master header is rewritten,
/// so no zone is touched (INV-D6). Anything already open stays open.
pub fn change_master_password(guardian: &GuardianClient, layout: &Layout, old: &[u8], new: &[u8], kdf: Kdf) -> Result<(), UnlockError> {
    let header = load_header(&layout.master_header(), is_master_header)?;
    let changed = match guardian.change_master_password(&header, old, new, kdf) {
        Ok(bytes) => bytes,
        Err(ClientError::Refused(Failure::WrongPassword)) => return Err(UnlockError::WrongPassword),
        Err(other) => return Err(other.into()),
    };
    Ok(store_header(&layout.master_header(), &changed)?)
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
    if new.is_none() && matches!(kind, ZoneKind::Vault(_)) {
        // It would still be locked, with no password of its own. Taking it away is another thing (`Library::open_up`).
        return Err(UnlockError::NoZone);
    }
    let (path, zone_header) = zone_header(layout, kind)?;
    let master_header = load_header(&layout.master_header(), is_master_header)?;
    let changed = match guardian.change_zone_password(&zone_header, Some(&master_header), current, new.unwrap_or(&[]), new.map(|_| kdf)) {
        Ok(bytes) => bytes,
        Err(ClientError::Refused(Failure::WrongPassword)) => {
            make_up(guardian, current, 1 + usize::from(has_own_password(&zone_header)));
            return Err(UnlockError::WrongPassword);
        }
        Err(other) => return Err(other.into()),
    };
    Ok(store_header(&path, &changed)?)
}

/// Closes the protected zones of the library being left, for every session, and wipes every key from the
/// guardian (INV-S10). The ids of its zones mean nothing to the next library, so none is kept.
pub fn close_every_zone(state: &State, old: Option<&Library>) {
    state.open_zones.close_all();
    state.zone_ids.lock().unwrap_or_else(|p| p.into_inner()).clear();
    state.jobs.forget_protected();
    if let Some(library) = old {
        library.open_kinds().into_iter().for_each(|zone| library.close_zone(zone));
    }
    let _ = state.guardian.lock_all();
}

/// Puts another library in the place of the open one, whose zones close first. Blocking.
pub fn switch_library(state: &State, next: Library) {
    let _gate = state.zone_gate.blocking_lock();
    close_every_zone(state, state.library().as_deref());
    state.set_library(next);
}

/// Makes the protected zones a restored library came without, empty and opened by the master password.
pub fn add_missing_zones(guardian: &GuardianClient, layout: &Layout, master_password: &[u8]) -> Result<(), SetupError> {
    let mut registry = ZoneRegistry::load(layout)?;
    let missing: Vec<ZoneKind> = [ZoneKind::Private, ZoneKind::Hidden].into_iter().filter(|kind| registry.find(*kind).is_none()).collect();
    if missing.is_empty() {
        return Ok(());
    }
    guardian.unlock_master(&load_header(&layout.master_header(), is_master_header)?, master_password)?;
    let made = missing.into_iter().try_for_each(|kind| {
        let dir = registry.add(layout, kind)?.dir.clone();
        let (zone, header) = guardian.create_zone(None)?;
        store_header(&layout.zone_header(&dir), &header)?;
        Ok(guardian.lock(&zone)?)
    });
    let _ = guardian.lock_master();
    made
}

/// Whether `password` is the master password of the library there.
pub fn is_master_password(guardian: &GuardianClient, layout: &Layout, password: &[u8]) -> Result<(), SetupError> {
    guardian.unlock_master(&load_header(&layout.master_header(), is_master_header)?, password)?;
    Ok(guardian.lock_master()?)
}

/// Undoes an unlock whose index did not open: its keys leave the guardian, unless another session has the zone
/// open and is using them.
pub fn abandon_unlock(state: &State, library: &Library, zones: &[(ZoneKind, String)]) {
    for (zone, id) in zones.iter().filter(|(zone, _)| !state.open_zones.any_open(*zone)) {
        library.close_zone(*zone);
        let _ = state.guardian.lock(id);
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
        let library = Library::open(dir.path()).unwrap();
        let mut opened = Vec::new();
        assert_eq!(unlock_all(&guardian, &library, b"own", &mut opened), Err(UnlockError::WrongPassword));
        unlock_all(&guardian, &library, b"master", &mut opened).unwrap();
        let kinds: Vec<ZoneKind> = opened.iter().map(|(k, _)| *k).collect();
        assert_eq!(kinds, [ZoneKind::Private, ZoneKind::Hidden]);
        for (_, id) in &opened {
            assert!(guardian.index_key(id).is_ok());
        }
        assert_eq!(guardian.create_zone(None), Err(ClientError::Refused(Failure::Locked)), "the master key is gone again");
    }

    /// A service state around the library in `dir`, with its zones made and Private open for session "a".
    fn state_with_private_open(dir: &std::path::Path) -> (State, String) {
        let state = State::new(([127, 0, 0, 1], 1).into(), dir.join("config.json"), dir.join("default"), false, String::new());
        let library = Library::open(&dir.join("library")).unwrap();
        let layout = Layout::new(library.root());
        setup(&state.guardian, &layout, b"master", None, Some(b"own"), FLOOR).unwrap();
        let id = unlock_zone(&state.guardian, &layout, ZoneKind::Private, b"master", true).unwrap();
        assert!(open_index(&state.guardian, &library, ZoneKind::Private, &id));
        state.zone_ids.lock().unwrap().insert(ZoneKind::Private, id.clone());
        state.open_zones.mark_open("a", ZoneKind::Private);
        state.set_library(library);
        (state, id)
    }

    #[test]
    fn leaving_a_library_closes_its_zones_for_every_session_and_wipes_every_key() {
        let dir = tempfile::tempdir().unwrap();
        let (state, private) = state_with_private_open(dir.path());
        let library = state.library().unwrap();
        // A key nobody recorded goes as well.
        let hidden = unlock_zone(&state.guardian, &Layout::new(library.root()), ZoneKind::Hidden, b"own", true).unwrap();
        state.open_zones.mark_open("b", ZoneKind::Hidden);

        close_every_zone(&state, Some(&library));
        for id in [&private, &hidden] {
            assert_eq!(state.guardian.index_key(id), Err(ClientError::Refused(Failure::Locked)));
        }
        assert!(!library.is_zone_open(ZoneKind::Private));
        assert!(!state.open_zones.any_open(ZoneKind::Private) && !state.open_zones.any_open(ZoneKind::Hidden));
        assert!(state.zone_ids.lock().unwrap().is_empty());
    }

    #[test]
    fn an_unlock_that_fails_midway_leaves_no_key_unless_another_session_uses_the_zone() {
        let dir = tempfile::tempdir().unwrap();
        let (state, private) = state_with_private_open(dir.path());
        let library = state.library().unwrap();
        let hidden = unlock_zone(&state.guardian, &Layout::new(library.root()), ZoneKind::Hidden, b"own", true).unwrap();
        abandon_unlock(&state, &library, &[(ZoneKind::Private, private.clone()), (ZoneKind::Hidden, hidden.clone())]);
        assert!(state.guardian.index_key(&private).is_ok(), "session a still has Private open");
        assert_eq!(state.guardian.index_key(&hidden), Err(ClientError::Refused(Failure::Locked)));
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

    /// Without the fixed wait of the API, which hides the difference on a fast computer.
    #[test]
    fn a_failed_unlock_does_the_same_work_whatever_was_wrong() {
        let tmp = tempfile::tempdir().unwrap();
        let (made, empty) = (Layout::new(tmp.path().join("made")), Layout::new(tmp.path().join("empty")));
        fs::create_dir(tmp.path().join("made")).unwrap();
        let guardian = guardian();
        setup(&guardian, &made, b"master", None, Some(b"own"), DEFAULT_KDF).unwrap();
        // One with no password of its own, one that has it, the same two when the master does not open them, and none.
        let cases = [
            (&made, ZoneKind::Private, true),
            (&made, ZoneKind::Hidden, true),
            (&made, ZoneKind::Private, false),
            (&made, ZoneKind::Hidden, false),
            (&empty, ZoneKind::Hidden, true),
        ];
        let mut quickest = [std::time::Duration::MAX; 5];
        // In turns, so a moment when the computer is busy does not fall on one of them only.
        for _ in 0..4 {
            for ((layout, zone, master_allowed), best) in cases.iter().zip(&mut quickest) {
                let started = std::time::Instant::now();
                assert!(unlock_zone(&guardian, layout, *zone, b"not it", *master_allowed).is_err());
                *best = started.elapsed().min(*best);
            }
        }
        // One password more or less is at least half as much again.
        let (least, most) = (quickest.iter().min().unwrap(), quickest.iter().max().unwrap());
        assert!(*most < *least * 7 / 5, "{quickest:?}");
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
        let (dir, layout, guardian) = ready();
        change_master_password(&guardian, &layout, b"master pw", b"brand new", FLOOR).unwrap();
        let library = Library::open(dir.path()).unwrap();
        let mut opened = Vec::new();
        assert_eq!(unlock_all(&guardian, &library, b"master pw", &mut opened).unwrap_err(), UnlockError::WrongPassword);
        unlock_all(&guardian, &library, b"brand new", &mut opened).unwrap();
        assert_eq!(opened.len(), 2);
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

    /// A real library, the real guardian and real sealing: after a zone is locked, none of what the user put in
    /// it (names, titles, tags, content, even what was deleted) can be found in any file of the library, and
    /// nothing opens until it is unlocked again (docs/protected-zones.md, step 14).
    #[test]
    fn a_locked_zone_leaves_no_trace_of_what_it_held_anywhere_in_the_library() {
        use laniakea_core::{ImportMode, ItemQuery, Library, SortKey};

        struct TestSealer<'a> {
            guardian: &'a GuardianClient,
            zone: String,
        }
        impl laniakea_core::Sealer for TestSealer<'_> {
            fn new_file_key(&self, _z: ZoneKind, file: &str) -> laniakea_core::Result<Vec<u8>> {
                self.guardian.new_file_key(&self.zone, file).map_err(sealed_error)
            }
            fn rewrap(&self, _: ZoneKind, _: ZoneKind, _: &str, _: &[u8]) -> laniakea_core::Result<Vec<u8>> {
                Err(CoreError::Locked)
            }
            fn seal(&self, _z: ZoneKind, file: &str, s: laniakea_core::SealStream, key: &[u8], plain: &[u8]) -> laniakea_core::Result<Vec<u8>> {
                self.guardian.seal(&self.zone, file, stream(s), key, plain).map_err(sealed_error)
            }
            fn open(&self, _z: ZoneKind, file: &str, s: laniakea_core::SealStream, key: &[u8], container: &[u8]) -> laniakea_core::Result<Vec<u8>> {
                self.guardian.open(&self.zone, file, stream(s), key, container).map_err(sealed_error)
            }
            fn begin_seal(&self, _z: ZoneKind, file: &str, key: &[u8]) -> laniakea_core::Result<Box<dyn laniakea_core::Sealing + '_>> {
                Ok(Box::new(ServiceSealing(self.guardian.begin_seal(&self.zone, file, key).map_err(sealed_error)?)))
            }

            fn open_blocks(&self, _z: ZoneKind, file: &str, key: &[u8], part: laniakea_core::SealedPart<'_>) -> laniakea_core::Result<Vec<u8>> {
                self.guardian.open_blocks(&self.zone, file, key, part).map_err(sealed_error)
            }
        }
        // A 1x1 PNG: valid image bytes whose signature must never appear in a sealed file.
        const PNG: [u8; 67] = [
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
            0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
            0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];

        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("library");
        let layout = Layout::new(&root);
        let guardian = guardian();
        let library = Library::open_with(&root, Box::new(laniakea_core::InProcessDecoder)).unwrap();
        setup(&guardian, &layout, b"canary-master", None, None, FLOOR).unwrap();

        let zone = unlock_zone(&guardian, &layout, ZoneKind::Private, b"canary-master", true).unwrap();
        assert!(open_index(&guardian, &library, ZoneKind::Private, &zone));
        let sealer = TestSealer { guardian: &guardian, zone: zone.clone() };

        let folder = library.create_zone_folder(ZoneKind::Private, laniakea_core::PRIVATE_ROOT, "canary-folder-name").unwrap();
        let (kept, doomed) = (dir.path().join("canary-kept-file.png"), dir.path().join("canary-deleted-file.png"));
        fs::write(&kept, PNG).unwrap();
        fs::write(&doomed, PNG).unwrap();
        let report = library.import_to_zone(ZoneKind::Private, &folder, &[&kept, &doomed], ImportMode::Copy, &sealer).unwrap();
        assert_eq!(report.imported, 2);
        let query = ItemQuery {
            folder_id: folder.clone(),
            text: String::new(),
            tags: vec![],
            any_tags: vec![],
            hidden_kinds: vec![],
            sort: SortKey::Name,
            seed: 0,
            deep: true,
        };
        let items = library.list_items_across(&query, &[ZoneKind::Private], 0, 10).unwrap().items;
        assert_eq!(items.len(), 2);
        let (keep_id, doom_id) = (items[1].id.clone(), items[0].id.clone());
        let open = [ZoneKind::Private];
        library.tag_items_across(std::slice::from_ref(&keep_id), &["canary-tag-name".into()], &open).unwrap();
        library.set_zone_item_title(ZoneKind::Private, &keep_id, "canary-title-text").unwrap();
        library.zone_thumbnail(ZoneKind::Private, &keep_id, &sealer).unwrap();
        library.delete_zone_item(ZoneKind::Private, &doom_id).unwrap();
        library.rename_zone_folder(ZoneKind::Private, &folder, "canary-renamed-folder").unwrap();

        // Locked: the index closes first, then the key goes.
        library.close_zone(ZoneKind::Private);
        guardian.lock(&zone).unwrap();

        assert!(library.list_items_across(&query, &[ZoneKind::Private], 0, 10).map_or(true, |page| page.items.is_empty()), "a locked zone lists nothing");
        assert!(library.zone_thumbnail(ZoneKind::Private, &keep_id, &sealer).is_err());
        assert!(library.list_all_tags_across(&[ZoneKind::Private]).unwrap().is_empty());

        let needles: [&[u8]; 9] = [
            b"canary-folder-name",
            b"canary-renamed-folder",
            b"canary-kept-file",
            b"canary-deleted-file",
            b"canary-tag-name",
            b"canary-title-text",
            b"canary-master",
            &PNG[..8],
            b"IHDR",
        ];
        let mut scanned = 0;
        let mut stack = vec![root.clone()];
        while let Some(path) = stack.pop() {
            for entry in fs::read_dir(&path).unwrap() {
                let entry = entry.unwrap().path();
                if entry.is_dir() {
                    stack.push(entry);
                    continue;
                }
                let bytes = fs::read(&entry).unwrap();
                let shown = entry.strip_prefix(&root).unwrap().to_string_lossy().into_owned();
                for needle in needles {
                    assert!(!bytes.windows(needle.len()).any(|w| w == needle), "{} appears in {shown}", String::from_utf8_lossy(needle));
                    assert!(!shown.contains(&*String::from_utf8_lossy(needle)), "{} appears in the name {shown}", String::from_utf8_lossy(needle));
                }
                scanned += 1;
            }
        }
        assert!(scanned >= 6, "the scan really looked at the zone's files: {scanned}");
    }
}
