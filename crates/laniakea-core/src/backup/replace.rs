//! Putting a restored library in the place of the one that is there, in the same folder (docs/backup.md).
//!
//! The new one is restored whole beside the old one, in a folder of its own. Then the old one is moved out and the new
//! one in, by renaming, and only when the new one has opened is the old one deleted. What has to move is written down
//! first, so a cut halfway (a crash, a power cut) is finished the next time the library opens: at every moment both
//! libraries are whole on the disk, and it is known which one was wanted.

use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::layout::{Layout, SWAP};
use crate::library::Library;
use crate::wipe::wipe_file;
use crate::zones::ZoneRegistry;

/// Where the new library is restored.
const INCOMING: &str = ".laniakea-incoming";
/// Where the old one waits to be deleted.
const OUTGOING: &str = ".laniakea-outgoing";
/// How long a file that another program has open is waited for, in tenths of a second.
const PATIENCE: u32 = 50;

/// What moves, by its name in the library's folder.
#[derive(Serialize, Deserialize)]
struct Swap {
    old: Vec<String>,
    new: Vec<String>,
}

/// The folder inside a library where a backup is restored before it takes that library's place, or joins it.
pub fn incoming_dir(root: &Path) -> PathBuf {
    root.join(INCOMING)
}

fn remove_tree(dir: &Path) -> Result<()> {
    match fs::remove_dir_all(dir) {
        Err(err) if err.kind() != ErrorKind::NotFound => Err(err.into()),
        _ => Ok(()),
    }
}

/// Deletes what was restored there, whether or not it was used.
pub fn discard_incoming(root: &Path) -> Result<()> {
    remove_tree(&incoming_dir(root))
}

/// Deletes a library that was replaced. Its Public index is overwritten: it names files that may no longer be readable
/// anywhere else.
fn discard_outgoing(root: &Path) -> Result<()> {
    let old = root.join(OUTGOING);
    for name in ["public.db", "public.db-wal"] {
        let _ = wipe_file(&old.join("index").join(name));
    }
    remove_tree(&old)
}

/// Renames, waiting a little when the system says that something inside is in use: an antivirus or a thumbnail being read
/// is done in a moment.
fn rename(from: &Path, to: &Path) -> Result<()> {
    for _ in 0..PATIENCE {
        match fs::rename(from, to) {
            Err(err) if cfg!(windows) && err.kind() == ErrorKind::PermissionDenied => std::thread::sleep(Duration::from_millis(100)),
            done => return Ok(done?),
        }
    }
    Ok(fs::rename(from, to)?)
}

/// Whether a name of the new library is still where it was restored.
fn waiting(root: &Path, name: &str) -> bool {
    incoming_dir(root).join(name).exists()
}

/// The old one out, the new one in. What an earlier, cut run already moved is left as it is.
fn forward(root: &Path, swap: &Swap) -> Result<()> {
    let outgoing = root.join(OUTGOING);
    fs::create_dir_all(&outgoing)?;
    for name in &swap.old {
        let (here, out) = (root.join(name), outgoing.join(name));
        // With its replacement already moved, what is here is the new one.
        let still_old = waiting(root, name) || !swap.new.contains(name);
        if still_old && here.exists() && !out.exists() {
            rename(&here, &out)?;
        }
    }
    for name in &swap.new {
        if waiting(root, name) {
            rename(&incoming_dir(root).join(name), &root.join(name))?;
        }
    }
    Ok(())
}

/// The way back: the new one out, the old one in again.
fn backward(root: &Path, swap: &Swap) -> Result<()> {
    let outgoing = root.join(OUTGOING);
    for name in &swap.new {
        let here = root.join(name);
        if !waiting(root, name) && here.exists() && (outgoing.join(name).exists() || !swap.old.contains(name)) {
            rename(&here, &incoming_dir(root).join(name))?;
        }
    }
    for name in &swap.old {
        if outgoing.join(name).exists() {
            rename(&outgoing.join(name), &root.join(name))?;
        }
    }
    Ok(())
}

/// Everything in `root` that belongs to its library, and anything else that has a name the new one needs. Files the user
/// left beside them are not touched.
fn names_of(root: &Path, new: &[String]) -> Result<Vec<String>> {
    let registry = ZoneRegistry::load(&Layout::new(root))?;
    let fixed = ["laniakea.json", "master.hdr", "master.hdr.bak", "zones.json", "index", "Public", "trash"];
    let zones = registry.entries().iter().map(|zone| zone.dir.clone()).chain(registry.vaults().map(|id| id.to_string()));
    let mut names: Vec<String> = fixed.into_iter().map(str::to_owned).chain(zones).chain(new.iter().cloned()).collect();
    names.sort();
    names.dedup();
    names.retain(|name| root.join(name).exists());
    Ok(names)
}

fn write_down(root: &Path, swap: &Swap) -> Result<()> {
    let partial = root.join(format!("{SWAP}.part"));
    let mut file = File::create(&partial)?;
    file.write_all(&serde_json::to_vec(swap).expect("plain struct"))?;
    file.sync_all()?;
    drop(file);
    Ok(fs::rename(partial, root.join(SWAP))?)
}

/// Puts the library restored in [`incoming_dir`] in the place of the one in `root`, and opens it. The old one must not be
/// open anywhere. It ends with the new library in place and the old one deleted, or with the old one back as it was.
pub fn replace_library(root: &Path) -> Result<Library> {
    let incoming = incoming_dir(root);
    if !Layout::exists(&incoming) {
        return Err(Error::NotFound);
    }
    discard_outgoing(root)?;
    let new = fs::read_dir(&incoming)?.map(|e| e?.file_name().into_string().map_err(|_| Error::InvalidName)).collect::<Result<Vec<_>>>()?;
    let swap = Swap { old: names_of(root, &new)?, new };
    write_down(root, &swap)?;
    match forward(root, &swap).and_then(|()| Library::open_in_place(root)) {
        Ok(library) => {
            settle(root);
            Ok(library)
        }
        Err(err) => {
            // Should even this fail, the next opening finishes the swap instead.
            backward(root, &swap)?;
            fs::remove_file(root.join(SWAP))?;
            let _ = fs::remove_dir(root.join(OUTGOING));
            let _ = discard_incoming(root);
            Err(err)
        }
    }
}

/// The new library is the one from here on. A file that cannot be deleted now goes with the next opening.
fn settle(root: &Path) {
    if fs::remove_file(root.join(SWAP)).is_ok() {
        let _ = discard_outgoing(root);
        let _ = discard_incoming(root);
    }
}

/// Finishes a swap that was cut, and clears what a restore that never got that far left behind.
pub(crate) fn recover(root: &Path) -> Result<()> {
    match fs::read(root.join(SWAP)) {
        Ok(bytes) => {
            forward(root, &serde_json::from_slice(&bytes).map_err(|_| Error::InvalidRequest)?)?;
            settle(root);
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {
            let _ = discard_outgoing(root);
            let _ = discard_incoming(root);
        }
        Err(err) => return Err(err.into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two libraries told apart by a file: the old one in place, the new one waiting. And a file that is neither's.
    fn two(root: &Path) -> Swap {
        for (at, name) in [(root.to_owned(), "old"), (incoming_dir(root), "new")] {
            drop(open(&at));
            fs::write(at.join("Public").join(format!("{name}.txt")), name).unwrap();
            fs::write(at.join("master.hdr"), name).unwrap();
        }
        fs::create_dir(root.join("trash")).unwrap();
        fs::write(root.join("mine.txt"), "mine").unwrap();
        let new: Vec<String> = ["laniakea.json", "master.hdr", "index", "Public"].map(String::from).to_vec();
        Swap { old: names_of(root, &new).unwrap(), new }
    }

    fn open(root: &Path) -> Library {
        Library::open_with(root, Box::new(crate::InProcessDecoder)).unwrap()
    }

    /// Which library is in place, once checked that it is all of one and nothing of the other.
    fn in_place(root: &Path) -> &'static str {
        let name = if root.join("Public/new.txt").exists() { "new" } else { "old" };
        assert_eq!(fs::read_dir(root.join("Public")).unwrap().count(), 1);
        assert_eq!(fs::read_to_string(root.join("master.hdr")).unwrap(), name);
        assert_eq!(root.join("trash").exists(), name == "old");
        assert_eq!(fs::read_to_string(root.join("mine.txt")).unwrap(), "mine");
        for left in [INCOMING, OUTGOING, SWAP] {
            assert!(!root.join(left).exists(), "{left}");
        }
        name
    }

    #[test]
    fn the_new_library_takes_the_place_of_the_old_one_and_nothing_else() {
        let tmp = tempfile::tempdir().unwrap();
        two(tmp.path());
        replace_library(tmp.path()).unwrap();
        assert_eq!(in_place(tmp.path()), "new");
    }

    #[test]
    fn a_new_library_that_does_not_open_gives_the_old_one_back() {
        let tmp = tempfile::tempdir().unwrap();
        two(tmp.path());
        fs::write(incoming_dir(tmp.path()).join("laniakea.json"), r#"{"format":99}"#).unwrap();
        assert!(matches!(replace_library(tmp.path()), Err(Error::FormatTooNew)));
        assert_eq!(in_place(tmp.path()), "old");
        drop(open(tmp.path()));
    }

    #[test]
    fn a_swap_cut_after_any_step_is_finished_by_the_next_opening_or_can_be_undone() {
        // Each rename is a step; `steps` of them are done before the cut.
        for undo in [false, true] {
            for steps in 0..=9 {
                let tmp = tempfile::tempdir().unwrap();
                let root = tmp.path();
                let swap = two(root);
                write_down(root, &swap).unwrap();
                fs::create_dir(root.join(OUTGOING)).unwrap();
                let out = swap.old.iter().map(|n| (root.join(n), root.join(OUTGOING).join(n)));
                let into = swap.new.iter().map(|n| (incoming_dir(root).join(n), root.join(n)));
                assert_eq!(out.len() + into.len(), 9);
                out.chain(into).take(steps).for_each(|(from, to)| fs::rename(from, to).unwrap());
                assert!(Layout::exists(root), "still known as a library after {steps} steps");
                if undo {
                    backward(root, &swap).unwrap();
                    fs::remove_file(root.join(SWAP)).unwrap();
                }
                drop(open(root));
                assert_eq!(in_place(root), if undo { "old" } else { "new" }, "{steps} steps");
            }
        }
    }
}
