//! Key headers on disk, each with a copy (GDD 5.4: "cabecera dañada → se restaura desde la copia").
//!
//! A header holds only wrapped keys and Argon2id settings, so its copy gives nobody more than the original.
//! The copy sits next to it as `<name>.bak`: a random name would not hide it from anyone who can read the
//! disk (the magic bytes give it away) and a fixed one makes recovery dependable. Core never reads a key
//! here: whether bytes are a valid header is decided by the caller (the key guardian's format code).

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

fn copy_of(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".bak");
    PathBuf::from(name)
}

/// Writes `bytes` to a temporary file, then renames it over `target`, so a crash leaves the old file or the new one.
fn replace(target: &Path, bytes: &[u8]) -> Result<()> {
    let mut name = target.as_os_str().to_owned();
    name.push(".tmp");
    let temp = PathBuf::from(name);
    {
        use std::io::Write;
        let mut file = fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    fs::rename(&temp, target)?;
    Ok(())
}

/// Saves a header and then its copy. At every moment at least one of the two is whole: the original is
/// replaced first, and the copy only after the original is safely written.
pub fn store_header(path: &Path, bytes: &[u8]) -> Result<()> {
    replace(path, bytes)?;
    replace(&copy_of(path), bytes)
}

/// Reads the header, or its copy when the original is missing or `valid` refuses it. The original is
/// repaired from the copy. Neither being valid is [`Error::HeaderDamaged`].
pub fn load_header(path: &Path, valid: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>> {
    if let Ok(bytes) = fs::read(path)
        && valid(&bytes)
    {
        return Ok(bytes);
    }
    match fs::read(copy_of(path)) {
        Ok(bytes) if valid(&bytes) => {
            // Best effort: a failed repair must not hide a header that works.
            let _ = replace(path, &bytes);
            Ok(bytes)
        }
        _ => Err(Error::HeaderDamaged),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accepts_good(bytes: &[u8]) -> bool {
        bytes.starts_with(b"GOOD")
    }

    #[test]
    fn a_stored_header_is_written_twice_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("zone.hdr");
        store_header(&path, b"GOOD one").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"GOOD one");
        assert_eq!(fs::read(copy_of(&path)).unwrap(), b"GOOD one");
        assert_eq!(load_header(&path, accepts_good).unwrap(), b"GOOD one");
        // No temporary file is left behind.
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn a_damaged_or_missing_original_is_restored_from_the_copy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("zone.hdr");
        store_header(&path, b"GOOD one").unwrap();

        fs::write(&path, b"garbage").unwrap();
        assert_eq!(load_header(&path, accepts_good).unwrap(), b"GOOD one");
        assert_eq!(fs::read(&path).unwrap(), b"GOOD one", "the original is repaired");

        fs::remove_file(&path).unwrap();
        assert_eq!(load_header(&path, accepts_good).unwrap(), b"GOOD one");
        assert!(path.is_file());
    }

    #[test]
    fn a_damaged_copy_is_ignored_while_the_original_works() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("zone.hdr");
        store_header(&path, b"GOOD one").unwrap();
        fs::write(copy_of(&path), b"garbage").unwrap();
        assert_eq!(load_header(&path, accepts_good).unwrap(), b"GOOD one");
    }

    #[test]
    fn both_damaged_or_both_missing_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("zone.hdr");
        assert!(matches!(load_header(&path, accepts_good), Err(Error::HeaderDamaged)));
        fs::write(&path, b"bad").unwrap();
        fs::write(copy_of(&path), b"bad").unwrap();
        assert!(matches!(load_header(&path, accepts_good), Err(Error::HeaderDamaged)));
    }

    #[test]
    fn a_new_version_replaces_both_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("zone.hdr");
        store_header(&path, b"GOOD one").unwrap();
        store_header(&path, b"GOOD two").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"GOOD two");
        assert_eq!(fs::read(copy_of(&path)).unwrap(), b"GOOD two");
    }
}
