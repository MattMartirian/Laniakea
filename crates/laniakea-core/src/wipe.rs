//! Removing a readable file so that its content does not stay on the disk after it.
//!
//! Deleting a file only drops its name: the bytes wait on the disk until something else needs the room. When a
//! file moves into a protected zone, its readable original is overwritten first (INV-S5). This is a best effort: an
//! SSD may keep an old copy of a block where no program can reach it. Whole-disk encryption covers that case.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::Path;

/// Whether another name on the disk shares this file's content. Overwriting it would destroy that one too.
#[cfg(windows)]
fn is_shared(file: &File) -> bool {
    // When it cannot be told, the content is left alone.
    winapi_util::file::information(file).map_or(true, |info| info.number_of_links() > 1)
}

#[cfg(unix)]
fn is_shared(file: &File) -> bool {
    use std::os::unix::fs::MetadataExt;
    file.metadata().map_or(true, |meta| meta.nlink() > 1)
}

fn overwrite(path: &Path) -> io::Result<()> {
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    if is_shared(&file) {
        return Ok(());
    }
    let mut left = file.metadata()?.len();
    file.seek(SeekFrom::Start(0))?;
    let zeros = [0u8; 64 * 1024];
    while left > 0 {
        let n = left.min(zeros.len() as u64) as usize;
        file.write_all(&zeros[..n])?;
        left -= n as u64;
    }
    file.sync_data()
}

/// Overwrites a file and deletes it. A file that cannot be overwritten (read-only, in use) is still deleted when the
/// system allows it. Only call this once a verified copy is safely on the disk.
pub(crate) fn wipe_file(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path)?.is_file() {
        let _ = overwrite(path);
    }
    fs::remove_file(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_content_is_overwritten_before_the_file_goes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.bin");
        fs::write(&path, vec![7u8; 150_000]).unwrap();
        overwrite(&path).unwrap();
        assert_eq!(fs::read(&path).unwrap(), vec![0u8; 150_000]);
        wipe_file(&path).unwrap();
        assert!(!path.exists());
        assert!(wipe_file(&path).is_err());
    }

    #[test]
    fn a_file_that_shares_its_content_with_another_name_is_deleted_without_touching_the_other() {
        let dir = tempfile::tempdir().unwrap();
        let (path, other) = (dir.path().join("a.bin"), dir.path().join("b.bin"));
        fs::write(&path, b"kept").unwrap();
        fs::hard_link(&path, &other).unwrap();
        wipe_file(&path).unwrap();
        assert!(!path.exists());
        assert_eq!(fs::read(&other).unwrap(), b"kept");
    }
}
