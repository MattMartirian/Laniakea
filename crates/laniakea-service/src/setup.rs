//! First-run setup (the wizard's back end): checks the chosen folder and creates the library in it, with its
//! master password and its Private and Hidden zones.
//!
//! The service orchestrates and the key guardian does the cryptography (see `protected`). Passwords arrive
//! here as bytes inside `Zeroizing` buffers, go to the guardian once and are wiped when the call ends. Nothing
//! here logs, and every failure is a short code that carries no path content or secret.
//!
//! Setup never leaves half a library behind: if any step fails, what this call created is removed, and the
//! service's settings file is written last, so a crash leaves a folder that the next run can still use.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use laniakea_core::{Layout, Library};
use laniakea_guardian::Kdf;
use laniakea_guardian::client::GuardianClient;
use serde::Serialize;
use zeroize::Zeroizing;

use crate::config::Config;
use crate::protected::{self, SetupError};

/// The least free space a new library may start with. Thumbnails and the index grow with use, and a
/// disk that is nearly full would fail halfway through an import.
pub const MIN_FREE_BYTES: u64 = 1 << 30;

/// What is known about a folder the user may pick.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FolderCheck {
    /// Empty or not there yet (or an unfinished library of ours, which setup can finish).
    pub empty: bool,
    pub writable: bool,
    pub enough_space: bool,
    pub free_bytes: u64,
}

/// Why a setup did not happen. Codes only; the API turns each into one short answer.
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    InvalidPath,
    InvalidPassword,
    NotEmpty,
    NotWritable,
    NoSpace,
    AlreadySetUp,
    Failed,
}

fn nearest_existing(path: &Path) -> Option<&Path> {
    path.ancestors().find(|p| p.exists())
}

/// True when a folder, and a file inside it, can be made and removed under `dir`. A folder is probed rather
/// than a file because the nearest existing parent of a new library is often a drive root such as `C:\`,
/// where an ordinary Windows user may create folders but not files. The library is made as folders there.
pub fn writable(dir: &Path) -> bool {
    let mut bytes = [0u8; 6];
    if getrandom::fill(&mut bytes).is_err() {
        return false;
    }
    let name: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let probe = dir.join(format!(".laniakea-probe-{name}"));
    let made = fs::create_dir(&probe).is_ok() && fs::File::create(probe.join("probe")).is_ok();
    let _ = fs::remove_dir_all(&probe);
    made
}

/// Whether the folder is empty, or missing, or holds a library of ours whose setup never finished.
fn usable(path: &Path) -> io::Result<bool> {
    match fs::read_dir(path) {
        Ok(mut entries) => {
            if entries.next().is_none() {
                return Ok(true);
            }
            Ok(Layout::exists(path) && !protected::is_set_up(&Layout::new(path)))
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(err) => Err(err),
    }
}

/// Looks at a folder without changing anything in it.
pub fn check_folder(path: &Path) -> Result<FolderCheck, Failure> {
    if !path.is_absolute() {
        return Err(Failure::InvalidPath);
    }
    if path.is_file() {
        return Err(Failure::InvalidPath);
    }
    let empty = usable(path).map_err(|_| Failure::InvalidPath)?;
    let Some(anchor) = nearest_existing(path) else { return Err(Failure::InvalidPath) };
    if !anchor.is_dir() {
        return Err(Failure::InvalidPath);
    }
    let free_bytes = fs4::available_space(anchor).unwrap_or(0);
    Ok(FolderCheck { empty, writable: writable(anchor), enough_space: free_bytes >= MIN_FREE_BYTES, free_bytes })
}

/// Everything the user decided that setup needs.
pub struct Request {
    pub path: PathBuf,
    pub master_password: Zeroizing<Vec<u8>>,
    pub private_password: Option<Zeroizing<Vec<u8>>>,
    pub hidden_password: Option<Zeroizing<Vec<u8>>>,
    pub master_unlocks_single: bool,
}

/// Creates the library, sets up the master password and both zones, and records the library in the
/// service's settings. On any failure what was created is removed. Blocking: it runs Argon2id.
pub fn create_library(guardian: &GuardianClient, request: &Request, config_path: &Path, kdf: Kdf) -> Result<Library, Failure> {
    let secrets = [Some(&request.master_password), request.private_password.as_ref(), request.hidden_password.as_ref()];
    if secrets.into_iter().flatten().any(|password| password.is_empty()) {
        return Err(Failure::InvalidPassword);
    }
    let check = check_folder(&request.path)?;
    if !check.empty {
        return Err(Failure::NotEmpty);
    }
    if !check.writable {
        return Err(Failure::NotWritable);
    }
    if !check.enough_space {
        return Err(Failure::NoSpace);
    }

    let root = request.path.as_path();
    let layout = Layout::new(root);
    if protected::is_set_up(&layout) {
        return Err(Failure::AlreadySetUp);
    }
    let existed = root.exists();
    let had_library = Layout::exists(root);

    let built = (|| {
        let library = Library::open(root).map_err(|_| Failure::Failed)?;
        protected::setup(
            guardian,
            &layout,
            &request.master_password,
            request.private_password.as_ref().map(|p| p.as_slice()),
            request.hidden_password.as_ref().map(|p| p.as_slice()),
            kdf,
        )
        .map_err(|err| match err {
            SetupError::AlreadySetUp => Failure::AlreadySetUp,
            _ => Failure::Failed,
        })?;
        let mut config = Config::load(config_path);
        config.library = Some(root.to_owned());
        config.master_unlocks_single = request.master_unlocks_single;
        config.save(config_path).map_err(|_| Failure::Failed)?;
        Ok(library)
    })();

    if built.is_err() {
        // The library handle is gone by now, so its files can be removed (Windows keeps open files).
        remove_created(root, existed, had_library);
    }
    built
}

/// Removes what a failed setup made: the whole folder if it did not exist, else what is inside it, since
/// an existing folder had to be empty. An unfinished library of ours is left for the next try.
fn remove_created(root: &Path, existed: bool, had_library: bool) {
    if had_library {
        return;
    }
    if !existed {
        let _ = fs::remove_dir_all(root);
        return;
    }
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let path = entry.path();
            let _ = if path.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use laniakea_crypto::password::KdfParams;
    use laniakea_guardian::client::find_guardian;
    use std::time::Duration;

    const FLOOR: Kdf = Kdf { m_kib: KdfParams::MIN.m_kib, t: KdfParams::MIN.t, p: KdfParams::MIN.p };

    fn guardian() -> GuardianClient {
        let program = find_guardian();
        assert!(program.is_file(), "build the guardian first: cargo build -p laniakea-guardian");
        GuardianClient::new(&program, Duration::from_secs(120))
    }

    fn pw(text: &str) -> Zeroizing<Vec<u8>> {
        Zeroizing::new(text.as_bytes().to_vec())
    }

    fn request(path: PathBuf) -> Request {
        Request {
            path,
            master_password: pw("throwaway master"),
            private_password: None,
            hidden_password: Some(pw("throwaway hidden")),
            master_unlocks_single: false,
        }
    }

    #[test]
    fn a_missing_or_empty_folder_passes_and_a_used_one_does_not() {
        let tmp = tempfile::tempdir().unwrap();
        let missing = tmp.path().join("new").join("deeper");
        let check = check_folder(&missing).unwrap();
        assert!(check.empty && check.writable && check.free_bytes > 0);
        assert!(check_folder(tmp.path()).unwrap().empty);

        fs::write(tmp.path().join("photo.jpg"), b"x").unwrap();
        assert!(!check_folder(tmp.path()).unwrap().empty);
        assert_eq!(check_folder(&tmp.path().join("photo.jpg")), Err(Failure::InvalidPath));
        assert_eq!(check_folder(Path::new("relative")), Err(Failure::InvalidPath));
        // Checking changed nothing.
        assert!(!missing.exists());
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[test]
    fn creates_a_set_up_library_and_records_it() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("library");
        let config = tmp.path().join("config").join("config.json");
        let library = create_library(&guardian(), &request(root.clone()), &config, FLOOR).unwrap();
        assert_eq!(library.root(), root);
        assert!(protected::is_set_up(&Layout::new(&root)));
        let saved = Config::load(&config);
        assert_eq!(saved.library.as_deref(), Some(root.as_path()));
        assert!(!saved.master_unlocks_single);
        // The master password opens both zones; Hidden also opens with its own password.
        let layout = Layout::new(&root);
        let g = guardian();
        assert!(protected::unlock_zone(&g, &layout, laniakea_core::ZoneKind::Private, b"throwaway master", true).is_ok());
        assert!(protected::unlock_zone(&g, &layout, laniakea_core::ZoneKind::Hidden, b"throwaway hidden", false).is_ok());
        assert!(protected::unlock_zone(&g, &layout, laniakea_core::ZoneKind::Hidden, b"nope", true).is_err());
        let _ = g.lock_all();
    }

    #[test]
    fn a_second_setup_of_the_same_library_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("library");
        let config = tmp.path().join("config.json");
        drop(create_library(&guardian(), &request(root.clone()), &config, FLOOR).unwrap());
        assert_eq!(create_library(&guardian(), &request(root), &config, FLOOR).err(), Some(Failure::NotEmpty));
    }

    #[test]
    fn a_failure_leaves_nothing_behind() {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config.json");
        // A cost below the allowed floor makes the guardian refuse after the library folder exists.
        let weak = Kdf { m_kib: 8, t: 1, p: 1 };

        let fresh = tmp.path().join("fresh");
        assert_eq!(create_library(&guardian(), &request(fresh.clone()), &config, weak).err(), Some(Failure::Failed));
        assert!(!fresh.exists(), "a folder this call made is removed");

        let empty = tmp.path().join("empty");
        fs::create_dir(&empty).unwrap();
        assert_eq!(create_library(&guardian(), &request(empty.clone()), &config, weak).err(), Some(Failure::Failed));
        assert!(empty.is_dir() && fs::read_dir(&empty).unwrap().next().is_none(), "an empty folder is left empty");
        assert!(!config.exists(), "no settings are written for a failed setup");
    }

    #[test]
    fn an_empty_password_is_refused_before_anything_is_made() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("library");
        let mut bad = request(root.clone());
        bad.master_password = pw("");
        assert_eq!(create_library(&guardian(), &bad, &tmp.path().join("c.json"), FLOOR).err(), Some(Failure::InvalidPassword));
        assert!(!root.exists());
    }

    #[test]
    fn an_unfinished_library_can_be_finished() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("library");
        // A library that was opened but never set up, as an interrupted run leaves it.
        drop(Library::open(&root).unwrap());
        assert!(check_folder(&root).unwrap().empty);
        let config = tmp.path().join("config.json");
        assert!(create_library(&guardian(), &request(root.clone()), &config, FLOOR).is_ok());
        assert!(protected::is_set_up(&Layout::new(&root)));
    }
}
