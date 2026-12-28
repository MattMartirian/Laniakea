//! Reading a backup back: checking it whole, and restoring it into an empty folder.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

use super::Watch;
use super::format::{BackupInfo, Sink, read_info, read_rest};
use crate::error::{Error, Result};
use crate::import::hash_file;

/// The settings files a backup brought, by name.
pub type Settings = Vec<(String, Vec<u8>)>;

/// Where a restore works until everything is in place: inside the chosen folder, so moving it out is instant.
const WORKPLACE: &str = ".laniakea-restore";
/// The file that makes a folder a library. It goes in last, so a restore cut before the end leaves no library.
const MARKER: &str = "laniakea.json";

struct Check(Settings);

impl Sink for Check {
    fn setting(&mut self, name: String, bytes: Vec<u8>) -> Result<()> {
        self.0.push((name, bytes));
        Ok(())
    }
    fn folder(&mut self, _: &Path) -> Result<()> {
        Ok(())
    }
    fn begin(&mut self, _: &Path) -> Result<Box<dyn Write>> {
        Ok(Box::new(io::sink()))
    }
    fn done(&mut self, _: &Path, _: i64, _: &blake3::Hash) -> Result<()> {
        Ok(())
    }
}

/// Reads what a backup says about itself, and nothing else of it.
pub fn read_backup_info(input: &mut dyn Read) -> Result<BackupInfo> {
    read_info(input)
}

/// Reads a backup to its end and checks every file in it. Writes nothing.
pub fn check_backup(input: &mut dyn Read, watch: &mut Watch) -> Result<(BackupInfo, Settings)> {
    let info = read_info(input)?;
    let mut found = Check(Vec::new());
    read_rest(input, &mut found, watch)?;
    Ok((info, found.0))
}

/// Files finished at a time. Each one waits for the drive, which takes many of those waits together as well as one.
const FINISHERS: usize = 16;

/// A file whose bytes are all written, and what they have to be.
struct Written {
    target: PathBuf,
    modified: i64,
    hash: blake3::Hash,
}

impl Written {
    /// Gives the file its time, makes sure it is on the drive, and reads it back.
    fn finish(&self) -> Result<()> {
        let file = File::options().write(true).open(&self.target)?;
        if let Some(time) = u64::try_from(self.modified).ok().and_then(|ms| UNIX_EPOCH.checked_add(Duration::from_millis(ms))) {
            // The scan tells a changed file by its time, so it has to be the one the index knows.
            file.set_modified(time)?;
        }
        file.sync_data()?;
        drop(file);
        if hash_file(&self.target)? != self.hash.to_hex().as_str() {
            return Err(Error::VerifyFailed);
        }
        Ok(())
    }
}

/// Finishes files until there are no more, or until one fails here or in another thread.
fn finish_all(files: Arc<Mutex<Receiver<Written>>>, failed: &AtomicBool) -> Result<()> {
    while !failed.load(Ordering::Relaxed) {
        // The lock is only held while waiting for the next one, not while finishing it.
        let next = files.lock().expect("nothing panics while holding it").recv();
        let Ok(file) = next else { break };
        file.finish().inspect_err(|_| failed.store(true, Ordering::Relaxed))?;
    }
    Ok(())
}

/// Reads the files of a backup into `base` while other threads finish them. When it returns every file is on the drive
/// and is what it was, or it failed; either way nothing is still being written.
fn restore_files(input: &mut dyn Read, base: &Path, watch: &mut Watch) -> Result<Settings> {
    let failed = AtomicBool::new(false);
    thread::scope(|scope| {
        let (written, files) = sync_channel(FINISHERS);
        let files = Arc::new(Mutex::new(files));
        let finishers: Vec<_> = (0..FINISHERS)
            .map(|_| {
                scope.spawn({
                    let files = files.clone();
                    let failed = &failed;
                    move || finish_all(files, failed)
                })
            })
            .collect();
        // Only they hold it, so once they have all stopped a file sent is an error and not a wait without end.
        drop(files);
        let mut restore = Restore { base: base.to_owned(), settings: Vec::new(), seen: HashSet::new(), written };
        let read = read_rest(input, &mut restore, watch);
        let Restore { settings, written, .. } = restore;
        drop(written);
        // Their failure comes first: it is the reason why the reading stopped.
        for finisher in finishers {
            finisher.join().unwrap_or(Err(Error::VerifyFailed))?;
        }
        read?;
        Ok(settings)
    })
}

struct Restore {
    base: PathBuf,
    settings: Settings,
    seen: HashSet<PathBuf>,
    written: SyncSender<Written>,
}

impl Sink for Restore {
    fn setting(&mut self, name: String, bytes: Vec<u8>) -> Result<()> {
        self.settings.push((name, bytes));
        Ok(())
    }

    fn folder(&mut self, path: &Path) -> Result<()> {
        Ok(fs::create_dir_all(self.base.join(path))?)
    }

    fn begin(&mut self, path: &Path) -> Result<Box<dyn Write>> {
        let target = self.base.join(path);
        let parent = target.parent().expect("inside the workplace").to_owned();
        if !self.seen.contains(&parent) {
            fs::create_dir_all(&parent)?;
            self.seen.insert(parent);
        }
        // Never over another file: a backup names each one once.
        Ok(Box::new(BufWriter::with_capacity(256 * 1024, File::create_new(target)?)))
    }

    fn done(&mut self, path: &Path, modified: i64, hash: &blake3::Hash) -> Result<()> {
        let file = Written { target: self.base.join(path), modified, hash: *hash };
        self.written.send(file).map_err(|_| Error::VerifyFailed)
    }
}

/// Whether a library can be restored there: the folder is missing, empty, or only holds what an earlier try left.
pub fn can_restore_into(dest: &Path) -> bool {
    match fs::read_dir(dest) {
        Ok(entries) => entries.flatten().all(|e| e.file_name() == WORKPLACE),
        Err(err) => err.kind() == io::ErrorKind::NotFound,
    }
}

/// Restores a backup into `dest`, which must be empty or not exist. Call [`check_backup`] first: this checks everything
/// again, but the point is to know that a backup is good before writing anything.
///
/// It ends with the whole library in place, or with `dest` as it was.
pub fn restore_backup(input: &mut dyn Read, dest: &Path, watch: &mut Watch) -> Result<(BackupInfo, Settings)> {
    if !can_restore_into(dest) {
        return Err(Error::NameTaken);
    }
    let existed = dest.is_dir();
    let base = dest.join(WORKPLACE);
    let done = (|| {
        if base.exists() {
            fs::remove_dir_all(&base)?;
        }
        fs::create_dir_all(&base)?;
        let info = read_info(input)?;
        if !info.parts.has_library() {
            return Err(Error::InvalidRequest);
        }
        let settings = restore_files(input, &base, watch)?;
        if !base.join(MARKER).is_file() {
            return Err(Error::VerifyFailed);
        }
        put_in_place(&base, dest)?;
        Ok((info, settings))
    })();
    if done.is_err() {
        let _ = fs::remove_dir_all(&base);
        if !existed {
            // Only if it is empty, which it is unless someone else put something there.
            let _ = fs::remove_dir(dest);
        }
    }
    done
}

/// Moves everything out of the workplace, the marker last.
fn put_in_place(base: &Path, dest: &Path) -> Result<()> {
    let mut names: Vec<_> = fs::read_dir(base)?.map(|e| Ok(e?.file_name())).collect::<io::Result<_>>()?;
    names.sort_by_key(|name| name == MARKER);
    let mut moved = Vec::new();
    for name in names {
        if let Err(err) = fs::rename(base.join(&name), dest.join(&name)) {
            // Back into the workplace, which the caller then clears.
            for name in moved {
                let _ = fs::rename(dest.join(&name), base.join(&name));
            }
            return Err(err.into());
        }
        moved.push(name);
    }
    let _ = fs::remove_dir(base);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_file_that_is_not_what_it_was_stops_them_all() {
        let tmp = tempfile::tempdir().unwrap();
        let failed = AtomicBool::new(false);
        let (written, files) = sync_channel(100);
        for n in 0..100 {
            let target = tmp.path().join(n.to_string());
            fs::write(&target, b"bytes").unwrap();
            let hash = blake3::hash(if n == 40 { b"other" } else { b"bytes" });
            written.send(Written { target, modified: 1_700_000_000_000, hash }).unwrap();
        }
        let files = Arc::new(Mutex::new(files));
        assert!(matches!(finish_all(files.clone(), &failed), Err(Error::VerifyFailed)));
        // The sender is still there: without the flag this would wait for more files for ever.
        assert!(finish_all(files, &failed).is_ok());
        assert!(written.send(Written { target: PathBuf::new(), modified: 0, hash: blake3::hash(b"") }).is_err());
    }
}
