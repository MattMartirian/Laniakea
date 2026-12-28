use std::fs;
use std::path::Path;

use super::format::BackupParts;
use super::*;
use crate::layout::Layout;
use crate::model::{ImportMode, ItemQuery, SortKey};
use crate::{PUBLIC_ROOT, ROOT};

const KEYS: [(ZoneKind, [u8; 32]); 2] = [(ZoneKind::Private, [2; 32]), (ZoneKind::Hidden, [3; 32])];

fn open(root: &Path) -> Library {
    Library::open_with(root, Box::new(crate::InProcessDecoder)).unwrap()
}

/// A library with a file in a folder, an empty folder, a tag, and something in each protected zone.
fn library(root: &Path) -> Library {
    let library = open(root);
    let layout = Layout::new(root);
    fs::write(layout.master_header(), b"wrapped master key").unwrap();
    for (kind, key) in KEYS {
        let dir = ZoneRegistry::load(&layout).unwrap().add(&layout, kind).unwrap().dir.clone();
        fs::write(layout.zone_header(&dir), b"wrapped zone key").unwrap();
        library.open_zone(kind, &key).unwrap();
        library.create_zone_folder(kind, crate::ids::root_of(kind), "canary-zone-folder").unwrap();
        let data = layout.zone_data(&dir, &"ab".repeat(16));
        fs::create_dir_all(data.parent().unwrap()).unwrap();
        fs::write(data, format!("sealed {kind:?}")).unwrap();
    }
    let trips = library.create_folder(PUBLIC_ROOT, "Trips").unwrap();
    library.create_folder(PUBLIC_ROOT, "Empty").unwrap();
    let source = root.parent().unwrap().join("notes.txt");
    fs::write(&source, vec![9u8; 600_000]).unwrap();
    library.import(&trips, &[&source], ImportMode::Copy).unwrap();
    let ids = library.list_item_ids_across(&everything(), &[]).unwrap();
    library.tag_items(&ids, &["beach".into()]).unwrap();
    library
}

fn everything() -> ItemQuery {
    ItemQuery { folder_id: ROOT.into(), text: String::new(), tags: vec![], any_tags: vec![], hidden_kinds: vec![], sort: SortKey::Name, seed: 0, deep: true }
}

/// Every file and folder of a library with its content, but for what SQLite makes beside an open index.
fn contents(root: &Path) -> Vec<(String, Option<Vec<u8>>)> {
    let mut all = Vec::new();
    tree(root, "", true, &mut |path, file| {
        if !path.ends_with("-wal") && !path.ends_with("-shm") {
            all.push((path.to_owned(), file.map(|f| fs::read(f).unwrap())));
        }
        Ok(())
    })
    .unwrap();
    all
}

fn back_up(library: &Library, parts: BackupParts) -> Vec<u8> {
    let backup = library.begin_backup(parts).unwrap();
    let info = backup.measure().unwrap();
    let mut out = Vec::new();
    let failed = backup.write(&info, &[("service.json", b"{}")], &mut out, &mut |_| Ok(())).unwrap();
    assert!(failed.is_empty());
    out
}

fn restore(bytes: &[u8], dest: &Path) -> Result<(BackupInfo, Settings)> {
    restore_backup(&mut &bytes[..], dest, &mut |_| Ok(()))
}

#[test]
fn a_whole_backup_restores_an_identical_library() {
    let tmp = tempfile::tempdir().unwrap();
    let (root, dest) = (tmp.path().join("lib"), tmp.path().join("restored"));
    let bytes = back_up(&library(&root), BackupParts::ALL);
    // Closed by now, so its indexes are at rest.
    let before = contents(&root);
    fs::remove_dir_all(&root).unwrap();

    let (info, settings) = check_backup(&mut bytes.as_slice(), &mut |_| Ok(())).unwrap();
    assert_eq!((info.parts, settings), (BackupParts::ALL, vec![("service.json".into(), b"{}".to_vec())]));
    restore(&bytes, &dest).unwrap();
    assert_eq!(contents(&dest), before);

    let library = open(&dest);
    assert!(library.tree().unwrap()[0].children.iter().any(|f| f.name == "Empty"));
    let report = library.scan().unwrap();
    assert_eq!((report.folders_added, report.items_added, report.items_refreshed, report.missing), (0, 0, 0, 0));
    for (kind, key) in KEYS {
        library.open_zone(kind, &key).unwrap();
        assert_eq!(library.zone_tree(kind).unwrap().children[0].name, "canary-zone-folder");
    }
}

#[test]
fn closed_zones_are_copied_without_their_keys_and_say_nothing_readable() {
    let tmp = tempfile::tempdir().unwrap();
    let library = library(&tmp.path().join("lib"));
    KEYS.iter().for_each(|(kind, _)| library.close_zone(*kind));
    let bytes = back_up(&library, BackupParts::ALL);
    assert!(!bytes.windows(18).any(|w| w == b"canary-zone-folder"));
    let dest = tmp.path().join("restored");
    restore(&bytes, &dest).unwrap();
    let restored = open(&dest);
    restored.open_zone(ZoneKind::Hidden, &KEYS[1].1).unwrap();
    assert_eq!(restored.zone_tree(ZoneKind::Hidden).unwrap().children[0].name, "canary-zone-folder");
}

#[test]
fn only_what_was_picked_goes_in() {
    let tmp = tempfile::tempdir().unwrap();
    let library = library(&tmp.path().join("lib"));
    let parts = BackupParts { public: ZoneParts { structure: true, files: false }, hidden: ZoneParts { structure: false, files: true }, ..Default::default() };
    let dest = tmp.path().join("restored");
    let (_, settings) = restore(&back_up(&library, parts), &dest).unwrap();
    assert!(settings.is_empty());
    assert!(dest.join("Public/Trips").is_dir() && !dest.join("Public/Trips/notes.txt").exists());
    let zones = ZoneRegistry::load(&Layout::new(&dest)).unwrap();
    assert!(zones.find(ZoneKind::Private).is_none());
    let hidden = &zones.find(ZoneKind::Hidden).unwrap().dir;
    assert_eq!(fs::read(Layout::new(&dest).zone_data(hidden, &"ab".repeat(16))).unwrap(), b"sealed Hidden");
    // The item is still known, with its tag; the file is reported missing.
    let restored = open(&dest);
    assert_eq!(restored.scan().unwrap().missing, 1);
}

#[test]
fn a_damaged_or_cut_backup_restores_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let bytes = back_up(&library(&tmp.path().join("lib")), BackupParts::ALL);
    let dest = tmp.path().join("restored");
    for cut in [0, 1, 40, bytes.len() / 2, bytes.len() - 1] {
        assert!(restore(&bytes[..cut], &dest).is_err(), "cut at {cut}");
        assert!(!dest.exists());
    }
    let at = bytes.windows(100).position(|w| w == [9u8; 100]).unwrap();
    let mut bad = bytes.clone();
    bad[at + 50] ^= 1;
    assert!(matches!(check_backup(&mut bad.as_slice(), &mut |_| Ok(())), Err(Error::VerifyFailed)));
    fs::create_dir(&dest).unwrap();
    assert!(matches!(restore(&bad, &dest), Err(Error::VerifyFailed)));
    assert_eq!(fs::read_dir(&dest).unwrap().count(), 0, "an empty folder that was there stays, empty");
    let mut longer = bytes;
    longer.push(0);
    assert!(restore(&longer, &dest).is_err());
}

#[test]
fn a_restore_never_writes_over_something_that_is_there() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("lib");
    let bytes = back_up(&library(&root), BackupParts::ALL);
    let before = contents(&root);
    assert!(matches!(restore(&bytes, &root), Err(Error::NameTaken)));
    assert_eq!(contents(&root), before);
}

#[test]
fn a_backup_can_be_stopped_and_leaves_no_copy_of_an_index_behind() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("lib");
    let library = library(&root);
    {
        let backup = library.begin_backup(BackupParts::ALL).unwrap();
        let info = backup.measure().unwrap();
        let mut left = 3;
        let stopped = backup.write(&info, &[], &mut std::io::sink(), &mut |_| {
            left -= 1;
            if left == 0 { Err(Error::Cancelled) } else { Ok(()) }
        });
        assert!(matches!(stopped, Err(Error::Cancelled)));
    }
    assert!(!contents(&root).iter().any(|(path, _)| path.contains(SNAPSHOT)));
    // One that a crash left behind goes with the next opening.
    let left = with_suffix(&Layout::new(&root).public_db(), SNAPSHOT);
    fs::write(&left, b"names").unwrap();
    drop(library);
    drop(open(&root));
    assert!(!left.exists());
}

#[test]
fn a_file_that_changes_while_it_is_copied_is_named_and_not_passed_over() {
    let tmp = tempfile::tempdir().unwrap();
    let library = library(&tmp.path().join("lib"));
    let file = tmp.path().join("lib/Public/Trips/notes.txt");
    let backup = library.begin_backup(BackupParts::ALL).unwrap();
    let info = backup.measure().unwrap();
    let failed = backup.write(&info, &[], &mut std::io::sink(), &mut |_| Ok(fs::write(&file, b"shorter")?)).unwrap();
    // Changed again while its own bytes were being copied, so what was copied may be neither the old nor the new.
    assert_eq!(failed, ["Public/Trips/notes.txt"]);
}
