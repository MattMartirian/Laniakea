//! Library behavior on a real temporary folder: folders, import, listing,
//! moves, thumbnails and the Explorer scan.

use std::fs;
use std::path::{Path, PathBuf};

use image::{ImageBuffer, Rgb, Rgba};
use laniakea_core::{Error, ImportMode, ItemQuery, Library, NoSealer, PUBLIC_ROOT, ROOT, SortKey, TagFilter, ViewChange, ViewField, ZoneKind};

fn png(path: &Path, w: u32, h: u32) -> PathBuf {
    ImageBuffer::from_pixel(w, h, Rgb([200u8, 40, 90])).save(path).unwrap();
    path.to_owned()
}

fn query(folder: &str, text: &str) -> ItemQuery {
    ItemQuery { folder_id: folder.into(), text: text.into(), tags: vec![], any_tags: vec![], hidden_kinds: vec![], sort: SortKey::Name, seed: 0, deep: false }
}

fn setup() -> (tempfile::TempDir, Library, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let outside = tmp.path().join("outside");
    fs::create_dir(&outside).unwrap();
    let library = Library::open_with(&tmp.path().join("lib"), Box::new(laniakea_core::InProcessDecoder)).unwrap();
    (tmp, library, outside)
}

#[test]
fn new_library_has_public_and_a_locked_private_zone() {
    let (tmp, library, _) = setup();
    assert!(tmp.path().join("lib/Public").is_dir());
    assert!(tmp.path().join("lib/laniakea.json").is_file());
    let tree = library.tree().unwrap();
    assert_eq!(tree.len(), 2, "Hidden is never listed");
    assert_eq!(tree[0].id, PUBLIC_ROOT);
    assert_eq!(tree[1].zone, ZoneKind::Private);
    assert!(tree[1].locked && tree[1].count.is_none());
}

#[test]
fn folders_are_real_directories() {
    let (tmp, library, _) = setup();
    let trips = library.create_folder(PUBLIC_ROOT, "Trips").unwrap();
    let inner = library.create_folder(&trips, "2026").unwrap();
    assert!(tmp.path().join("lib/Public/Trips/2026").is_dir());
    assert!(matches!(library.create_folder(PUBLIC_ROOT, "trips"), Err(Error::NameTaken)));
    assert!(matches!(library.create_folder(&trips, ".."), Err(Error::InvalidName)));
    assert!(matches!(library.create_folder("nope", "x"), Err(Error::NotFound)));

    library.rename_folder(&trips, "Travel").unwrap();
    assert!(tmp.path().join("lib/Public/Travel/2026").is_dir());
    let tree = library.tree().unwrap();
    assert_eq!(tree[0].children[0].name, "Travel");
    assert_eq!(tree[0].children[0].children[0].id, inner);
    assert!(matches!(library.rename_folder(PUBLIC_ROOT, "x"), Err(Error::InvalidRequest)));
}

#[test]
fn what_is_in_public_can_be_found_on_the_disk_while_it_is_there() {
    let (tmp, library, outside) = setup();
    let trips = library.create_folder(PUBLIC_ROOT, "Trips").unwrap();
    library.import(&trips, &[png(&outside.join("a, b.png"), 4, 4)], ImportMode::Copy).unwrap();
    let cat = library.list_items(&query(&trips, ""), 0, 10).unwrap().items[0].id.clone();
    let public = tmp.path().join("lib/Public");

    assert_eq!(library.place_in_public(PUBLIC_ROOT, true).unwrap(), public);
    assert_eq!(library.place_in_public(&trips, true).unwrap(), public.join("Trips"));
    assert_eq!(library.place_in_public(&cat, false).unwrap(), public.join("Trips/a, b.png"));
    for (id, folder) in [("zone-private", true), ("zone-hidden", true), (&*trips, false), (&*cat, true), ("nope", true), ("nope", false)] {
        assert!(matches!(library.place_in_public(id, folder), Err(Error::NotFound)), "{id}");
    }

    fs::remove_file(public.join("Trips/a, b.png")).unwrap();
    assert!(matches!(library.place_in_public(&cat, false), Err(Error::NotFound)));
}

#[test]
fn import_copies_or_moves_and_keeps_what_it_cannot_read_as_a_plain_file() {
    let (tmp, library, outside) = setup();
    let a = png(&outside.join("a.png"), 40, 20);
    let b = png(&outside.join("b.png"), 10, 30);
    let text = outside.join("notes.png");
    fs::write(&text, b"not an image").unwrap();

    let report = library.import(PUBLIC_ROOT, &[&a, &text], ImportMode::Copy).unwrap();
    assert_eq!((report.imported, report.skipped + report.failed), (2, 0));
    assert!(a.exists(), "copy keeps the original");

    let report = library.import(PUBLIC_ROOT, &[&b], ImportMode::Move).unwrap();
    assert_eq!(report.imported, 1);
    assert!(!b.exists(), "move removes the original");
    assert!(tmp.path().join("lib/Public/b.png").is_file());

    // Same name again: a numbered copy, never an overwrite.
    library.import(PUBLIC_ROOT, &[&a], ImportMode::Copy).unwrap();
    let page = library.list_items(&query(PUBLIC_ROOT, ""), 0, 10).unwrap();
    let names: Vec<_> = page.items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["a.png", "a (2).png", "b.png", "notes.png"]);
    let item = page.items.iter().find(|i| i.name == "a.png").unwrap();
    assert_eq!((item.width, item.height, item.title.as_str()), (40, 20, "a"));
}

#[test]
fn listing_filters_the_subtree_only_when_searching() {
    let (_tmp, library, outside) = setup();
    let sub = library.create_folder(PUBLIC_ROOT, "Sub").unwrap();
    library.import(PUBLIC_ROOT, &[png(&outside.join("cat.png"), 4, 4)], ImportMode::Copy).unwrap();
    library.import(&sub, &[png(&outside.join("cat_100%.png"), 4, 4)], ImportMode::Copy).unwrap();

    assert_eq!(library.list_items(&query(PUBLIC_ROOT, ""), 0, 10).unwrap().total, 1);
    assert_eq!(library.list_items(&query(PUBLIC_ROOT, "cat"), 0, 10).unwrap().total, 2);
    // The root is a folder with no items of its own; looking under it shows everything.
    assert_eq!(library.list_items(&query(ROOT, ""), 0, 10).unwrap().total, 0);
    let mut under_root = query(ROOT, "");
    under_root.deep = true;
    let root = library.list_items(&under_root, 0, 10).unwrap();
    assert_eq!((root.total, root.items.len()), (2, 2));
    assert_eq!(library.list_shapes(&under_root).unwrap().len(), 2);
    // A folder lists its subfolders' items too when asked to.
    let mut deep = query(PUBLIC_ROOT, "");
    deep.deep = true;
    assert_eq!(library.list_items(&deep, 0, 10).unwrap().total, 2);
    assert_eq!(library.list_item_ids(&deep).unwrap().len(), 2);
    assert_eq!(library.list_items(&query(ROOT, "CAT"), 0, 10).unwrap().total, 2);
    // `%` is matched literally, not as a wildcard.
    assert_eq!(library.list_items(&query(ROOT, "100%"), 0, 10).unwrap().total, 1);
    assert_eq!(library.list_item_ids(&query(ROOT, "cat")).unwrap().len(), 2);
    assert_eq!(library.list_shapes(&query(&sub, "")).unwrap(), [1.0]);
    assert!(matches!(library.list_items(&query("zone-private", ""), 0, 10), Err(Error::NotFound)));
}

#[test]
fn moving_items_moves_their_files() {
    let (tmp, library, outside) = setup();
    let dest = library.create_folder(PUBLIC_ROOT, "Dest").unwrap();
    library.import(PUBLIC_ROOT, &[png(&outside.join("x.png"), 4, 4)], ImportMode::Copy).unwrap();
    let id = library.list_item_ids(&query(PUBLIC_ROOT, "")).unwrap().remove(0);

    assert_eq!(library.move_items(std::slice::from_ref(&id), &dest).unwrap(), 1);
    assert!(tmp.path().join("lib/Public/Dest/x.png").is_file());
    assert!(!tmp.path().join("lib/Public/x.png").exists());
    assert_eq!(library.list_item_ids(&query(&dest, "")).unwrap(), [id]);
}

#[test]
fn an_item_can_be_titled_apart_from_its_file() {
    let (tmp, library, outside) = setup();
    library.import(PUBLIC_ROOT, &[png(&outside.join("A.png"), 4, 4)], ImportMode::Copy).unwrap();
    let id = library.list_item_ids(&query(PUBLIC_ROOT, "")).unwrap().remove(0);
    let title = |lib: &Library| lib.list_items(&query(PUBLIC_ROOT, ""), 0, 10).unwrap().items[0].title.clone();
    assert_eq!(title(&library), "A");

    assert_eq!(library.set_item_title(&id, "  Archivo 1 ").unwrap(), "Archivo 1");
    assert_eq!(title(&library), "Archivo 1");
    assert!(tmp.path().join("lib/Public/A.png").is_file());
    // Found by its title and by its file name; sorted by title.
    assert_eq!(library.list_items(&query(PUBLIC_ROOT, "archivo"), 0, 10).unwrap().total, 1);
    assert_eq!(library.list_items(&query(PUBLIC_ROOT, "a.png"), 0, 10).unwrap().total, 1);

    assert!(matches!(library.set_item_title(&id, "bad\nname"), Err(Error::InvalidName)));
    assert!(matches!(library.set_item_title("missing", "x"), Err(Error::NotFound)));
    // Clearing it goes back to the file's name.
    assert_eq!(library.set_item_title(&id, "").unwrap(), "A");
    assert_eq!(title(&library), "A");
}

#[test]
fn manual_order_is_kept_per_folder_and_across_sorts() {
    let (_tmp, library, outside) = setup();
    let files: Vec<PathBuf> = ["a", "b", "c", "d"].iter().map(|n| png(&outside.join(format!("{n}.png")), 4, 4)).collect();
    library.import(PUBLIC_ROOT, &files, ImportMode::Copy).unwrap();
    let manual = |lib: &Library| {
        let mut q = query(PUBLIC_ROOT, "");
        q.sort = SortKey::Manual;
        lib.list_items(&q, 0, 10).unwrap().items.into_iter().map(|i| i.title).collect::<Vec<_>>()
    };
    let by_name = library.list_items(&query(PUBLIC_ROOT, ""), 0, 10).unwrap().items;
    let id = |title: &str| by_name.iter().find(|i| i.title == title).unwrap().id.clone();
    let mut q = query(PUBLIC_ROOT, "");
    q.sort = SortKey::Name;
    let named: Vec<String> = library.list_items(&q, 0, 10).unwrap().items.into_iter().map(|i| i.id).collect();
    assert_eq!(named.len(), 4);

    // d and c in front of a, then b at the very end.
    library.reorder_items(PUBLIC_ROOT, &[id("d"), id("c")], Some(&id("a"))).unwrap();
    library.reorder_items(PUBLIC_ROOT, &[id("b")], None).unwrap();
    assert_eq!(manual(&library), ["d", "c", "a", "b"]);
    // Another sort does not touch it.
    assert_eq!(library.list_items(&q, 0, 10).unwrap().items[0].title, "a");
    assert_eq!(manual(&library), ["d", "c", "a", "b"]);

    // A new item starts the order; a bad request changes nothing.
    library.import(PUBLIC_ROOT, &[png(&outside.join("e.png"), 4, 4)], ImportMode::Copy).unwrap();
    assert_eq!(manual(&library), ["e", "d", "c", "a", "b"]);
    assert!(library.reorder_items(PUBLIC_ROOT, &[id("a")], Some(&id("a"))).is_err());
    assert!(library.reorder_items(PUBLIC_ROOT, &["nope".into()], None).is_err());
    assert_eq!(manual(&library), ["e", "d", "c", "a", "b"]);

    // Moved items land at the start of their new folder.
    let dest = library.create_folder(PUBLIC_ROOT, "Dest").unwrap();
    library.move_items(&[id("b")], &dest).unwrap();
    assert_eq!(manual(&library), ["e", "d", "c", "a"]);
}

#[test]
fn every_view_keeps_its_own_manual_order() {
    let (_tmp, library, outside) = setup();
    let sub = library.create_folder(PUBLIC_ROOT, "Sub").unwrap();
    let files: Vec<PathBuf> = ["a", "b", "c"].iter().map(|n| png(&outside.join(format!("{n}.png")), 4, 4)).collect();
    library.import(&sub, &files, ImportMode::Copy).unwrap();
    library.import(PUBLIC_ROOT, &[png(&outside.join("z.png"), 4, 4)], ImportMode::Copy).unwrap();
    let manual = |view: &str, deep: bool| {
        let mut q = query(view, "");
        q.sort = SortKey::Manual;
        q.deep = deep;
        library.list_items(&q, 0, 10).unwrap().items.into_iter().map(|i| i.title).collect::<Vec<_>>()
    };
    let mut every = query(ROOT, "");
    every.deep = true;
    let all = library.list_items(&every, 0, 10).unwrap().items;
    let id = |title: &str| all.iter().find(|i| i.title == title).unwrap().id.clone();

    // Sub's own order, then the parent lists everything and orders it its own way.
    let place = |list: &[String], t: &str| list.iter().position(|x| x == t).unwrap();
    library.reorder_items(&sub, &[id("c")], Some(&id("a"))).unwrap();
    let in_sub = manual(&sub, false);
    assert_eq!(place(&in_sub, "c") + 1, place(&in_sub, "a"));
    library.reorder_items(PUBLIC_ROOT, &[id("b")], Some(&id("z"))).unwrap();
    let in_parent = manual(PUBLIC_ROOT, true);
    assert!(place(&in_parent, "b") < place(&in_parent, "z"));
    // The parent's move left the subfolder's own order alone.
    assert_eq!(manual(&sub, false), in_sub);
    // The root orders what it lists too.
    library.reorder_items(ROOT, &[id("z")], Some(&id("c"))).unwrap();
    assert!(place(&manual(ROOT, true), "z") < place(&manual(ROOT, true), "c"));
    assert_eq!(manual(&sub, false), in_sub);
}

#[test]
fn folders_sit_among_the_files_in_the_manual_order() {
    let (_tmp, library, outside) = setup();
    let first = library.create_folder(PUBLIC_ROOT, "First").unwrap();
    let second = library.create_folder(PUBLIC_ROOT, "Second").unwrap();
    let files: Vec<PathBuf> = ["a", "b", "c", "d"].iter().map(|n| png(&outside.join(format!("{n}.png")), 4, 4)).collect();
    library.import(PUBLIC_ROOT, &files, ImportMode::Copy).unwrap();
    let slots = |lib: &Library| lib.folder_slots(PUBLIC_ROOT, false).unwrap();
    // Unplaced folders come first, before every item.
    assert!(slots(&library).iter().all(|(_, slot)| *slot == 0));

    let mut q = query(PUBLIC_ROOT, "");
    q.sort = SortKey::Manual;
    let items = library.list_items(&q, 0, 10).unwrap().items;
    let id = |title: &str| items.iter().find(|i| i.title == title).unwrap().id.clone();
    // Put "First" before the third item, and "Second" at the very end.
    let third = items[2].id.clone();
    library.reorder_items(PUBLIC_ROOT, std::slice::from_ref(&first), Some(&third)).unwrap();
    library.reorder_items(PUBLIC_ROOT, std::slice::from_ref(&second), None).unwrap();
    let placed: std::collections::HashMap<_, _> = slots(&library).into_iter().collect();
    assert_eq!(placed[&first], 2);
    assert_eq!(placed[&second], 4);
    // Moving an item does not move the folders away from their neighbours.
    library.reorder_items(PUBLIC_ROOT, &[id(&items[0].title)], None).unwrap();
    let placed: std::collections::HashMap<_, _> = slots(&library).into_iter().collect();
    assert_eq!(placed[&first], 1);
    // The item went to the very end, after the last folder.
    assert_eq!(placed[&second], 3);
    // The item order is untouched by where folders sit.
    assert_eq!(library.list_items(&q, 0, 10).unwrap().items.len(), 4);
    // A folder that is not in the view is refused.
    let outside_view = library.create_folder(&first, "Inner").unwrap();
    assert!(library.reorder_items(PUBLIC_ROOT, &[outside_view], None).is_err());
}

#[test]
fn thumbnails_are_made_once_and_keep_transparency() {
    let (_tmp, library, outside) = setup();
    let alpha = outside.join("alpha.png");
    ImageBuffer::from_pixel(1600, 800, Rgba([0u8, 0, 0, 0])).save(&alpha).unwrap();
    library.import(PUBLIC_ROOT, &[png(&outside.join("big.png"), 2000, 1000), alpha], ImportMode::Copy).unwrap();

    for item in library.list_items(&query(PUBLIC_ROOT, ""), 0, 10).unwrap().items {
        let (path, mime) = library.thumbnail(&item.id).unwrap();
        let thumb = image::ImageReader::open(&path).unwrap().with_guessed_format().unwrap().decode().unwrap();
        assert_eq!((thumb.width(), thumb.height()), (640, 320));
        assert_eq!(mime, if item.title == "alpha" { "image/png" } else { "image/jpeg" });
        let (_, file_mime) = library.item_file(&item.id).unwrap();
        assert_eq!(file_mime, "image/png");
    }
    assert!(matches!(library.thumbnail("../../x"), Err(Error::NotFound)));
}

#[test]
fn scan_adopts_explorer_changes_and_flags_missing_files() {
    let (tmp, library, outside) = setup();
    library.import(PUBLIC_ROOT, &[png(&outside.join("kept.png"), 4, 4)], ImportMode::Copy).unwrap();
    let public = tmp.path().join("lib/Public");
    fs::create_dir(public.join("From Explorer")).unwrap();
    png(&public.join("From Explorer/new.png"), 8, 4);
    fs::write(public.join(".half.png.part"), b"partial copy").unwrap();
    fs::remove_file(public.join("kept.png")).unwrap();

    let report = library.scan().unwrap();
    assert_eq!((report.folders_added, report.items_added, report.missing), (1, 1, 1));
    let found = library.list_items(&query(ROOT, "new"), 0, 10).unwrap();
    assert_eq!(found.items[0].width, 8);
    assert!(library.list_items(&query(PUBLIC_ROOT, ""), 0, 10).unwrap().items[0].missing);

    // Running it again changes nothing.
    let again = library.scan().unwrap();
    assert_eq!((again.folders_added, again.items_added), (0, 0));
}

#[test]
fn a_file_edited_in_the_explorer_is_refreshed_quietly_by_the_next_scan() {
    let (tmp, library, outside) = setup();
    library.import(PUBLIC_ROOT, &[png(&outside.join("edited.png"), 4, 4), png(&outside.join("same.png"), 4, 4)], ImportMode::Copy).unwrap();
    let item = |name: &str| library.list_items(&query(PUBLIC_ROOT, name), 0, 10).unwrap().items.remove(0);
    let before = item("edited");
    library.thumbnail(&before.id).unwrap();

    // The picture is replaced by a bigger one, from outside the app.
    let path = tmp.path().join("lib/Public/edited.png");
    png(&path, 16, 8);
    let report = library.scan().unwrap();
    assert_eq!((report.items_added, report.items_refreshed, report.missing), (0, 1, 0));

    let after = item("edited");
    assert_eq!((after.id.clone(), after.width, after.height), (before.id.clone(), 16, 8), "same item, new size");
    assert!(after.size != before.size && !after.missing, "nothing is flagged: the change is accepted");
    assert_eq!(item("same").width, 4, "an untouched file stays as it was");
    // Its thumbnail is drawn again from the new picture.
    let (thumb, _) = library.thumbnail(&after.id).unwrap();
    assert!(fs::metadata(thumb).unwrap().len() > 0);

    // Nothing changed since: nothing to refresh.
    assert_eq!(library.scan().unwrap().items_refreshed, 0);
}

#[test]
fn reopening_keeps_everything() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("lib");
    let id = Library::open(&root).unwrap().create_folder(PUBLIC_ROOT, "Kept").unwrap();
    let tree = Library::open(&root).unwrap().tree().unwrap();
    assert_eq!(tree[0].children[0].id, id);
}

#[test]
fn deleting_sends_items_and_folders_to_the_trash() {
    let (tmp, library, outside) = setup();
    let trips = library.create_folder(PUBLIC_ROOT, "Trips").unwrap();
    let inner = library.create_folder(&trips, "2026").unwrap();
    let a = png(&outside.join("a.png"), 30, 30);
    let b = png(&outside.join("b.png"), 30, 30);
    library.import(&trips, &[a], ImportMode::Copy).unwrap();
    library.import(&inner, &[b], ImportMode::Copy).unwrap();
    assert_eq!(library.list_item_ids(&query(&trips, "")).unwrap().len(), 1);

    let first = library.list_item_ids(&query(&inner, "")).unwrap()[0].clone();
    library.thumbnail(&first).unwrap();
    library.delete_item(&first).unwrap();
    assert!(!tmp.path().join("lib/Public/Trips/2026/b.png").exists());
    assert!(library.list_item_ids(&query(&inner, "")).unwrap().is_empty());
    assert!(matches!(library.thumbnail(&first), Err(Error::NotFound)));
    library.delete_item(&first).unwrap(); // already gone: no error

    assert!(matches!(library.delete_folder(PUBLIC_ROOT), Err(Error::InvalidRequest)));
    assert_eq!(library.delete_folder(&trips).unwrap(), 1);
    assert!(!tmp.path().join("lib/Public/Trips").exists());
    assert!(library.tree().unwrap()[0].children.is_empty());
    assert!(matches!(library.delete_folder(&inner), Err(Error::NotFound)));

    // Both went to the trash, not away: two entries, files intact.
    let trash: Vec<_> = fs::read_dir(tmp.path().join("lib/trash")).unwrap().flatten().collect();
    assert_eq!(trash.len(), 2);
    let names: Vec<String> =
        trash.iter().flat_map(|e| fs::read_dir(e.path()).unwrap().flatten()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert!(names.contains(&"b.png".to_owned()) && names.contains(&"Trips".to_owned()));

    // Fresh entries survive a scan's purge.
    library.scan().unwrap();
    assert_eq!(fs::read_dir(tmp.path().join("lib/trash")).unwrap().count(), 2);
}

#[test]
fn folder_views_are_stored_cleared_and_checked() {
    let (_dir, lib, _src) = setup();
    let trips = lib.create_folder(PUBLIC_ROOT, "Trips").unwrap();
    let change = |folder: &str, field, value: Option<&str>| ViewChange { folder_id: folder.to_owned(), field, value: value.map(str::to_owned), below: true };
    lib.set_folder_views(&[change(ROOT, ViewField::Mode, Some("list")), change(&trips, ViewField::Sort, Some("name"))]).unwrap();
    let views = lib.folder_views().unwrap();
    assert_eq!(views.len(), 2);
    assert!(views.iter().any(|v| v.folder_id == ROOT && v.mode.as_deref() == Some("list") && v.mode_below && v.sort.is_none()));

    // Where subfolders go is a choice of its own.
    lib.set_folder_views(&[change(PUBLIC_ROOT, ViewField::Folders, Some("last"))]).unwrap();
    let views = lib.folder_views().unwrap();
    assert!(views.iter().any(|v| v.folder_id == PUBLIC_ROOT && v.folders.as_deref() == Some("last") && v.folders_below));
    lib.set_folder_views(&[change(PUBLIC_ROOT, ViewField::Folders, None)]).unwrap();

    lib.set_folder_views(&[change(&trips, ViewField::Subitems, Some("on"))]).unwrap();
    assert!(lib.folder_views().unwrap().iter().any(|v| v.folder_id == trips && v.subitems.as_deref() == Some("on")));
    assert!(lib.set_folder_views(&[change(&trips, ViewField::Subitems, Some("yes"))]).is_err());
    lib.set_folder_views(&[change(&trips, ViewField::Subitems, None)]).unwrap();

    // Clearing the only choice drops the row; unknown folders and values are refused.
    lib.set_folder_views(&[change(&trips, ViewField::Sort, None)]).unwrap();
    assert_eq!(lib.folder_views().unwrap().len(), 1);
    assert!(lib.set_folder_views(&[change(&"a".repeat(32), ViewField::Sort, Some("name"))]).is_err());
    assert!(lib.set_folder_views(&[change(&trips, ViewField::Mode, Some("<script>"))]).is_err());
}

/// The whole path through the real worker process. Needs the worker built and
/// `LANIAKEA_WORKER` pointing at it (CI does both); without it the test says so and passes.
#[test]
fn import_and_thumbnails_go_through_the_real_worker() {
    let Some(worker) = std::env::var_os("LANIAKEA_WORKER") else {
        eprintln!("LANIAKEA_WORKER is not set: skipping the real worker test");
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let outside = tmp.path().join("outside");
    fs::create_dir(&outside).unwrap();
    let pool = laniakea_worker::client::WorkerPool::new(Path::new(&worker), 2, std::time::Duration::from_secs(30));
    let library = Library::open_with(&tmp.path().join("lib"), Box::new(pool)).unwrap();

    let good = png(&outside.join("good.png"), 1000, 500);
    let fake = outside.join("fake.png");
    fs::write(&fake, b"this is not really a png").unwrap();
    let report = library.import(PUBLIC_ROOT, &[good, fake], ImportMode::Copy).unwrap();
    assert_eq!((report.imported, report.skipped + report.failed), (2, 0));

    let item = library.list_items(&query(PUBLIC_ROOT, ""), 0, 10).unwrap().items.remove(1);
    assert_eq!((item.width, item.height), (1000, 500));
    let (path, mime) = library.thumbnail(&item.id).unwrap();
    assert_eq!(mime, "image/jpeg");
    assert_eq!(image::load_from_memory(&fs::read(path).unwrap()).unwrap().width(), 640);
}

/// The manual order keeps its sequence through many moves, with and without room between neighbours.
#[test]
fn manual_order_survives_many_moves_and_crowded_gaps() {
    let (_tmp, library, outside) = setup();
    let folder = library.create_folder(PUBLIC_ROOT, "Crowd").unwrap();
    let files: Vec<PathBuf> = (0..30).map(|n| png(&outside.join(format!("p{n:02}.png")), 4, 4)).collect();
    library.import(&folder, &files, ImportMode::Copy).unwrap();
    let mut manual = query(&folder, "");
    manual.sort = SortKey::Manual;
    let listed = |library: &Library| library.list_item_ids(&manual).unwrap();
    let mut expected = listed(&library);
    assert_eq!(expected.len(), 30);
    // Squeeze everything in between the same two neighbours, far past the gap's capacity.
    let (a, b) = (expected[0].clone(), expected[1].clone());
    for round in 0..40 {
        let moving = expected[2 + (round % 18)].clone();
        if moving == b {
            continue;
        }
        library.reorder_items(&folder, std::slice::from_ref(&moving), Some(&b)).unwrap_or_else(|e| panic!("round {round}: {e}"));
        expected.retain(|id| *id != moving);
        let at = expected.iter().position(|id| *id == b).unwrap();
        expected.insert(at, moving);
        assert_eq!(listed(&library), expected, "round {round}");
    }
    // A block to the end, then back in front of the first.
    let block = vec![expected[10].clone(), expected[12].clone(), expected[14].clone()];
    library.reorder_items(&folder, &block, None).unwrap();
    expected.retain(|id| !block.contains(id));
    expected.extend(block.clone());
    assert_eq!(listed(&library), expected);
    library.reorder_items(&folder, &block, Some(&a)).unwrap();
    expected.retain(|id| !block.contains(id));
    let at = expected.iter().position(|id| *id == a).unwrap();
    for (n, id) in block.iter().enumerate() {
        expected.insert(at + n, id.clone());
    }
    assert_eq!(listed(&library), expected);
    // New arrivals land at the start, and the rest keeps its order.
    library.import(&folder, &[png(&outside.join("late.png"), 4, 4)], ImportMode::Copy).unwrap();
    let after = listed(&library);
    assert_eq!(after.len(), 31);
    assert_eq!(after[1..], expected[..]);
}

fn tagged(library: &Library, outside: &Path, names: &[&str]) -> Vec<String> {
    let files: Vec<PathBuf> = names.iter().map(|n| png(&outside.join(format!("{n}.png")), 4, 4)).collect();
    library.import(PUBLIC_ROOT, &files, ImportMode::Copy).unwrap();
    let all = library.list_items(&query(PUBLIC_ROOT, ""), 0, 50).unwrap().items;
    names.iter().map(|n| all.iter().find(|i| i.title == *n).unwrap().id.clone()).collect()
}

fn found(library: &Library, mut q: ItemQuery) -> Vec<String> {
    q.deep = true;
    let mut titles: Vec<String> = library.list_items(&q, 0, 50).unwrap().items.into_iter().map(|i| i.title).collect();
    titles.sort();
    titles
}

/// Every item of the library as (id, title, tags in the order given), sorted by title.
fn everything(library: &Library) -> Vec<(String, String, Vec<String>)> {
    let mut q = query(PUBLIC_ROOT, "");
    q.deep = true;
    let mut all: Vec<_> = library.list_items(&q, 0, 50).unwrap().items.into_iter().map(|i| (i.id, i.title, i.tags)).collect();
    all.sort_by(|a, b| a.1.cmp(&b.1));
    all
}

#[test]
fn moving_items_between_folders_and_renaming_a_folder_keeps_every_id_and_tag() {
    let (_tmp, library, outside) = setup();
    let ids = tagged(&library, &outside, &["a", "b", "c"]);
    library.tag_items(&[ids[0].clone(), ids[1].clone()], &["trip".into(), "sun".into()]).unwrap();
    library.tag_items(&[ids[2].clone()], &["trip".into()]).unwrap();
    let before = everything(&library);
    let counts = || library.list_all_tags().unwrap().iter().map(|t| (t.name.clone(), t.count)).collect::<Vec<_>>();
    let tags_before = counts();

    // Into a folder, deeper, back up to the root, and the folder that held them renamed along the way.
    let outer = library.create_folder(PUBLIC_ROOT, "Outer").unwrap();
    let inner = library.create_folder(&outer, "Inner").unwrap();
    library.move_items(&ids, &outer).unwrap();
    assert_eq!(everything(&library), before, "into a folder");
    library.move_items(&[ids[0].clone(), ids[1].clone()], &inner).unwrap();
    assert_eq!(everything(&library), before, "deeper");
    library.rename_folder(&outer, "Renamed").unwrap();
    assert_eq!(everything(&library), before, "after renaming the folder above");
    library.move_items(&ids, PUBLIC_ROOT).unwrap();
    assert_eq!(everything(&library), before, "back at the root");
    assert_eq!(counts(), tags_before, "no tag was lost, made or counted twice");

    // A search by tag still finds the same files wherever they sit.
    let mut by_tag = query(PUBLIC_ROOT, "");
    by_tag.tags = vec![TagFilter { tag: "sun".into(), exclude: false }];
    assert_eq!(found(&library, by_tag), ["a", "b"]);
}

#[test]
fn tags_are_made_assigned_filtered_and_looked_after() {
    let (_tmp, library, outside) = setup();
    let ids = tagged(&library, &outside, &["a", "b", "c", "d"]);
    // A tag made on a file, in one step, and a name that differs only in capitals is the same tag.
    assert_eq!(library.tag_items(&[ids[0].clone(), ids[1].clone()], &["contrato".into()]).unwrap(), 2);
    library.tag_items(&[ids[1].clone(), ids[2].clone()], &["contrato".into(), "viajes".into()]).unwrap();
    let tags = library.list_all_tags().unwrap();
    assert_eq!(tags.iter().map(|t| (t.name.as_str(), t.count)).collect::<Vec<_>>(), [("contrato", 3), ("viajes", 2)]);
    assert!(library.tag_items(&[ids[0].clone()], &["  ".into()]).is_err());
    // Names are lowercase with `_` for spaces, whatever was typed, and a filter reads them the same way.
    library.tag_items(&[ids[3].clone()], &["  Mi  Viaje Largo ".into()]).unwrap();
    assert!(library.list_all_tags().unwrap().iter().any(|t| t.name == "mi_viaje_largo"));
    let mut spaced = query(PUBLIC_ROOT, "");
    spaced.tags = vec![TagFilter { tag: "Mi viaje largo".into(), exclude: false }];
    assert_eq!(found(&library, spaced), ["d"]);
    // A file lists its tags in the order they were given, not alphabetically.
    library.tag_items(&[ids[3].clone()], &["aaa".into()]).unwrap();
    let listed = library.list_items(&query(PUBLIC_ROOT, ""), 0, 50).unwrap();
    let tags_of_d = &listed.items.iter().find(|i| i.id == ids[3]).unwrap().tags;
    assert_eq!(tags_of_d.last().map(String::as_str), Some("aaa"));
    // A new tag gets a pastel colour of its own; the colour is a valid `#rrggbb`.
    let made = library.list_all_tags().unwrap().into_iter().find(|t| t.name == "mi_viaje_largo").unwrap();
    let color = made.color.expect("new tags are coloured");
    assert!(color.len() == 7 && color.starts_with('#') && color[1..].bytes().all(|b| b.is_ascii_hexdigit()));
    library.delete_tag("mi viaje largo").unwrap();

    // Combined filters: all of these, none of those, and any of a group.
    let with = |tag: &str, exclude: bool| TagFilter { tag: tag.into(), exclude };
    let mut q = query(PUBLIC_ROOT, "");
    q.tags = vec![with("contrato", false), with("viajes", false)];
    assert_eq!(found(&library, q.clone()), ["b", "c"]);
    q.tags = vec![with("CONTRATO", false), with("viajes", true)];
    assert_eq!(found(&library, q.clone()), ["a"]);
    q.tags = vec![];
    q.any_tags = vec!["viajes".into(), "nada".into()];
    assert_eq!(found(&library, q.clone()), ["b", "c"]);
    q.tags = vec![with("contrato", true)];
    q.any_tags = vec![];
    assert_eq!(found(&library, q), ["d"]);

    // Taking a tag off the last file leaves an orphan, to be asked about; keeping it stops the asking.
    assert_eq!(library.untag_items(&[ids[1].clone(), ids[2].clone()], "viajes").unwrap(), ["viajes"]);
    library.keep_tag("viajes").unwrap();
    assert!(library.orphan_tags().unwrap().is_empty());
    // One made on purpose, with no files, is never an orphan; giving it files and removing them is.
    library.create_tag("recetas").unwrap();
    assert!(library.orphan_tags().unwrap().is_empty());
    library.tag_items(&[ids[3].clone()], &["recetas".into()]).unwrap();
    assert_eq!(library.untag_items(&[ids[3].clone()], "recetas").unwrap(), ["recetas"]);

    // Renaming onto an existing name joins the two; a name that is close to another is suggested.
    library.tag_items(&[ids[3].clone()], &["contratos".into()]).unwrap();
    let joined = library.rename_tag("contratos", "contrato").unwrap();
    assert_eq!((joined.name.as_str(), joined.count), ("contrato", 4));
    assert_eq!(library.similar_tags("contratos").unwrap(), ["contrato"]);
    assert_eq!(library.similar_tags("Rezetas").unwrap(), ["recetas"]);
    assert!(library.similar_tags("fotos").unwrap().is_empty());

    library.set_tag_color("contrato", Some("#ff8800")).unwrap();
    assert!(library.set_tag_color("contrato", Some("red")).is_err());
    assert_eq!(library.list_all_tags().unwrap()[0].color.as_deref(), Some("#ff8800"));
    library.delete_tag("contrato").unwrap();
    assert!(
        found(&library, {
            let mut q = query(PUBLIC_ROOT, "");
            q.tags = vec![with("contrato", false)];
            q
        })
        .is_empty()
    );
    assert!(library.list_items(&query(PUBLIC_ROOT, ""), 0, 50).unwrap().items.iter().all(|i| !i.tags.iter().any(|t| t == "contrato")));
}

/// The first bytes of an MP4 file: the app only checks the signature, never the rest of the container.
fn fake_mp4(path: &Path) -> PathBuf {
    let mut bytes = vec![0, 0, 0, 0x18, b'f', b't', b'y', b'p', b'i', b's', b'o', b'm', 0, 0, 2, 0];
    bytes.extend_from_slice(&[7u8; 4096]);
    fs::write(path, bytes).unwrap();
    path.to_owned()
}

#[test]
fn a_video_is_imported_and_scanned_by_its_signature_without_being_decoded() {
    let (tmp, library, outside) = setup();
    let good = fake_mp4(&outside.join("clip.mp4"));
    // Right extension, wrong content; and a video extension on an image.
    let fake = outside.join("fake.mp4");
    fs::write(&fake, b"this is not a video").unwrap();

    let report = library.import(PUBLIC_ROOT, &[&good, &fake], ImportMode::Copy).unwrap();
    assert_eq!((report.imported, report.skipped + report.failed), (2, 0));

    let page = library.list_items(&query(PUBLIC_ROOT, ""), 0, 10).unwrap();
    let item = &page.items[0];
    assert_eq!((item.name.as_str(), item.kind.as_str(), item.duration), ("clip.mp4", "video", None));
    assert!(item.width > 0 && item.height > 0, "a placeholder size keeps the layout working");
    let (path, mime) = library.item_file(&item.id).unwrap();
    assert_eq!(mime, "video/mp4");
    assert!(path.is_file());
    // Nothing here can draw a frame: the player supplies one.
    assert!(matches!(library.thumbnail(&item.id), Err(Error::NotFound)));

    // Explorer drops another one in the folder: the scan adopts it, and keeps the fake as a plain file.
    fake_mp4(&tmp.path().join("lib/Public/dropped.mp4"));
    fs::write(tmp.path().join("lib/Public/fake2.webm"), b"nope").unwrap();
    let scan = library.scan().unwrap();
    assert_eq!(scan.items_added, 2);
    let kinds: Vec<_> = library.list_items(&query(PUBLIC_ROOT, ""), 0, 10).unwrap().items.iter().map(|i| (i.name.clone(), i.kind.as_str())).collect();
    assert_eq!(kinds, [("clip.mp4", "video"), ("dropped.mp4", "video"), ("fake.mp4", "file"), ("fake2.webm", "file")].map(|(n, k)| (n.to_owned(), k)));
}

#[test]
fn a_video_learns_its_size_and_length_and_takes_a_frame_as_thumbnail_that_can_be_taken_back() {
    let (_tmp, library, outside) = setup();
    library.import(PUBLIC_ROOT, &[fake_mp4(&outside.join("clip.mp4")), png(&outside.join("still.png"), 8, 8)], ImportMode::Copy).unwrap();
    let items = library.list_items(&query(PUBLIC_ROOT, ""), 0, 10).unwrap().items;
    let video = items.iter().find(|i| i.name == "clip.mp4").unwrap().id.clone();
    let still = items.iter().find(|i| i.name == "still.png").unwrap().id.clone();

    // The player reports what it saw; nonsense and images are refused.
    library.set_video_meta(&video, 1920, 1080, 93_500).unwrap();
    let item = library.list_items(&query(PUBLIC_ROOT, ""), 0, 10).unwrap().items.into_iter().find(|i| i.id == video).unwrap();
    assert_eq!((item.width, item.height, item.duration), (1920, 1080, Some(93_500)));
    assert!(matches!(library.set_video_meta(&video, 0, 1080, 1), Err(Error::InvalidRequest)));
    assert!(matches!(library.set_video_meta(&video, 10, 10, u64::MAX), Err(Error::InvalidRequest)));
    assert!(matches!(library.set_video_meta(&still, 10, 10, 1), Err(Error::NotFound)));

    // First frame, then a better one, then taken back twice: the second undo has nothing left.
    let mut first = Vec::new();
    ImageBuffer::from_pixel(64, 36, Rgb([10u8, 200, 30])).write_to(&mut std::io::Cursor::new(&mut first), image::ImageFormat::Png).unwrap();
    let mut second = Vec::new();
    ImageBuffer::from_pixel(64, 36, Rgb([200u8, 10, 30])).write_to(&mut std::io::Cursor::new(&mut second), image::ImageFormat::Png).unwrap();
    assert!(matches!(library.thumbnail(&video), Err(Error::NotFound)));
    library.set_item_thumbnail(&video, first, &NoSealer).unwrap();
    let (path, _) = library.thumbnail(&video).unwrap();
    let kept = fs::read(&path).unwrap();
    library.set_item_thumbnail(&video, second, &NoSealer).unwrap();
    assert_ne!(fs::read(&path).unwrap(), kept, "the new frame replaced it");
    library.restore_thumbnail(&video, &NoSealer).unwrap();
    assert_eq!(fs::read(&path).unwrap(), kept, "taking it back returns the earlier frame");
    assert!(matches!(library.restore_thumbnail(&video, &NoSealer), Err(Error::NotFound)));

    // Undoing the very first frame leaves the video without one again.
    let mut third = Vec::new();
    ImageBuffer::from_pixel(8, 8, Rgb([1u8, 2, 3])).write_to(&mut std::io::Cursor::new(&mut third), image::ImageFormat::Png).unwrap();
    library.set_item_thumbnail(&video, third, &NoSealer).unwrap();
    library.restore_thumbnail(&video, &NoSealer).unwrap();
    // Not an image at all: refused, nothing changes.
    assert!(library.set_item_thumbnail(&video, b"not a picture".to_vec(), &NoSealer).is_err());
    assert_eq!(fs::read(library.thumbnail(&video).unwrap().0).unwrap(), kept);
    assert!(matches!(library.set_item_thumbnail(&still, vec![0], &NoSealer), Err(Error::Unsupported)));
}

#[test]
fn a_video_keeps_named_marks_that_survive_the_trash_and_refuse_nonsense() {
    let (_tmp, library, outside) = setup();
    library.import(PUBLIC_ROOT, &[fake_mp4(&outside.join("clip.mp4")), png(&outside.join("still.png"), 8, 8)], ImportMode::Copy).unwrap();
    let items = library.list_items(&query(PUBLIC_ROOT, ""), 0, 10).unwrap().items;
    let video = items.iter().find(|i| i.name == "clip.mp4").unwrap().id.clone();
    let still = items.iter().find(|i| i.name == "still.png").unwrap().id.clone();
    library.set_video_meta(&video, 1280, 720, 60_000).unwrap();

    // They come back earliest first, whatever order they were made in, and a name can be empty.
    let late = library.add_mark(&video, 42_000, "  Kill 1 ").unwrap();
    let early = library.add_mark(&video, 5_000, "").unwrap();
    assert_eq!(late.name, "Kill 1", "names are trimmed");
    let listed = library.marks(&video).unwrap();
    assert_eq!(listed.iter().map(|m| m.at_ms).collect::<Vec<_>>(), vec![5_000, 42_000]);

    library.rename_mark(&video, early.id, "momento epico").unwrap();
    library.rename_mark(&video, late.id, "").unwrap();
    let listed = library.marks(&video).unwrap();
    assert_eq!((listed[0].name.as_str(), listed[1].name.as_str()), ("momento epico", ""));

    // Nonsense is refused: images have no marks, names are short and plain, times are inside a video's range.
    assert!(matches!(library.add_mark(&still, 1, "x"), Err(Error::Unsupported)));
    assert!(matches!(library.add_mark(&video, u64::MAX, "x"), Err(Error::InvalidRequest)));
    assert!(matches!(library.add_mark(&video, 1, &"a".repeat(121)), Err(Error::InvalidRequest)));
    assert!(matches!(library.add_mark(&video, 1, "line\nbreak"), Err(Error::InvalidRequest)));
    assert!(matches!(library.rename_mark(&video, 999_999, "x"), Err(Error::NotFound)));
    assert!(matches!(library.marks("nope"), Err(Error::NotFound)));
    // A mark of one video cannot be reached through another.
    assert!(matches!(library.delete_mark(&still, early.id), Err(Error::Unsupported)));

    // Deleting the video and bringing it back from the trash gives the marks and the length back too.
    library.delete_item(&video).unwrap();
    assert!(matches!(library.marks(&video), Err(Error::NotFound)));
    let entry = library.list_trash(ZoneKind::Public).unwrap()[0].id.clone();
    library.restore_trash(ZoneKind::Public, &entry).unwrap();
    let back = library.marks(&video).unwrap();
    assert_eq!(back.iter().map(|m| (m.at_ms, m.name.as_str())).collect::<Vec<_>>(), vec![(5_000, "momento epico"), (42_000, "")]);
    let item = library.list_items(&query(PUBLIC_ROOT, ""), 0, 10).unwrap().items.into_iter().find(|i| i.id == video).unwrap();
    assert_eq!(item.duration, Some(60_000));

    library.delete_mark(&video, back[0].id).unwrap();
    assert_eq!(library.marks(&video).unwrap().len(), 1);
    assert!(matches!(library.delete_mark(&video, back[0].id), Err(Error::NotFound)));
}

#[test]
fn a_photo_with_no_camera_data_and_a_video_give_none_and_a_wrong_id_is_refused() {
    let (_tmp, library, outside) = setup();
    library.import(PUBLIC_ROOT, &[fake_mp4(&outside.join("clip.mp4")), png(&outside.join("still.png"), 8, 8)], ImportMode::Copy).unwrap();
    let items = library.list_items(&query(PUBLIC_ROOT, ""), 0, 10).unwrap().items;
    let video = items.iter().find(|i| i.name == "clip.mp4").unwrap().id.clone();
    let still = items.iter().find(|i| i.name == "still.png").unwrap().id.clone();
    assert!(library.item_exif(&still).unwrap().is_empty());
    assert!(library.item_exif(&video).unwrap().is_empty());
    assert!(matches!(library.item_exif("not-an-id"), Err(Error::NotFound)));
    assert!(matches!(library.item_exif(PUBLIC_ROOT), Err(Error::NotFound)));
}

#[test]
fn icons_and_tiffs_are_imported_and_a_tiff_gets_a_picture_the_browser_can_draw() {
    let (_tmp, library, outside) = setup();
    let ico = outside.join("app.ico");
    ImageBuffer::from_pixel(32, 32, Rgba([10u8, 120, 200, 255])).save(&ico).unwrap();
    let tiff = outside.join("scan.tiff");
    ImageBuffer::from_pixel(64, 48, Rgb([200u8, 40, 90])).save(&tiff).unwrap();
    let report = library.import(PUBLIC_ROOT, &[ico, tiff], ImportMode::Copy).unwrap();
    assert_eq!(report.imported, 2, "{report:?}");
    let items = library.list_items(&query(PUBLIC_ROOT, ""), 0, 10).unwrap().items;
    let icon = items.iter().find(|i| i.name == "app.ico").unwrap();
    assert_eq!((icon.width, icon.height), (32, 32));
    assert_eq!(library.item_file(&icon.id).unwrap().1, "image/x-icon");
    // The TIFF is drawn again as a PNG or JPEG, which the browser shows.
    let scan = items.iter().find(|i| i.name == "scan.tiff").unwrap();
    let (mime, data) = library.item_preview(&scan.id).unwrap();
    assert!(mime == "image/jpeg" || mime == "image/png");
    assert!(data.starts_with(b"\xff\xd8") || data.starts_with(b"\x89PNG"));
}

#[test]
fn a_song_is_imported_and_scanned_by_its_signature_and_learns_its_length() {
    let (tmp, library, outside) = setup();
    let mut mp3 = b"ID3\x04\x00\x00\x00\x00\x00\x00".to_vec();
    mp3.extend_from_slice(&[9u8; 2048]);
    fs::write(outside.join("song.mp3"), &mp3).unwrap();
    // Right extension, wrong content.
    fs::write(outside.join("fake.flac"), b"this is not audio").unwrap();

    let report = library.import(PUBLIC_ROOT, &[&outside.join("song.mp3"), &outside.join("fake.flac")], ImportMode::Copy).unwrap();
    assert_eq!((report.imported, report.skipped + report.failed), (2, 0));

    let item = library.list_items(&query(PUBLIC_ROOT, ""), 0, 10).unwrap().items.remove(1);
    assert_eq!((item.name.as_str(), item.kind.as_str(), item.duration), ("song.mp3", "audio", None));
    assert!(item.width > 0 && item.height > 0);
    assert_eq!(library.item_file(&item.id).unwrap().1, "audio/mpeg");
    // Nothing here can draw a picture of a song, and nothing in a song is an image.
    assert!(matches!(library.thumbnail(&item.id), Err(Error::NotFound)));

    library.set_audio_meta(&item.id, 215_000).unwrap();
    assert!(library.set_audio_meta(&item.id, u64::MAX).is_err());
    let item = library.list_items(&query(PUBLIC_ROOT, ""), 0, 10).unwrap().items.remove(1);
    assert_eq!(item.duration, Some(215_000));

    // A song has a timeline, so it can carry marks like a video.
    library.add_mark(&item.id, 12_000, "chorus").unwrap();
    assert_eq!(library.marks(&item.id).unwrap().len(), 1);

    // The scan adopts one dropped in the folder, and keeps a fake as a plain file.
    fs::write(tmp.path().join("lib/Public/dropped.wav"), [b"RIFF\0\0\0\0WAVEfmt ".as_slice(), &[0u8; 64]].concat()).unwrap();
    fs::write(tmp.path().join("lib/Public/fake2.ogg"), b"nope").unwrap();
    assert_eq!(library.scan().unwrap().items_added, 2);
}

/// A mono 16-bit WAV of a few seconds of a tone, a song the worker can really read.
fn real_wav(path: &Path) -> PathBuf {
    let rate = 8_000u32;
    let data: Vec<u8> = (0..rate * 3).flat_map(|i| (((i as f32 * 0.3).sin() * 20_000.0) as i16).to_le_bytes()).collect();
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&[1, 0, 1, 0]);
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&[2, 0, 16, 0]);
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    fs::write(path, out).unwrap();
    path.to_owned()
}

#[test]
fn a_song_is_described_once_kept_beside_the_thumbnails_and_read_again_when_it_changes() {
    let (_tmp, library, outside) = setup();
    library.import(PUBLIC_ROOT, &[real_wav(&outside.join("tone.wav"))], ImportMode::Copy).unwrap();
    let item = library.list_items(&query(PUBLIC_ROOT, ""), 0, 10).unwrap().items.remove(0);

    let info = library.audio_info(&item.id, &NoSealer).unwrap();
    assert_eq!((info.format.as_str(), info.sample_rate), ("wav", Some(8_000)));
    assert_eq!(info.peaks.len(), laniakea_worker::PEAK_COUNT);
    // Its length is now in the listing too, without the player having opened it.
    let listed = library.list_items(&query(PUBLIC_ROOT, ""), 0, 10).unwrap().items.remove(0);
    assert!(listed.duration.is_some_and(|ms| (2_900..=3_100).contains(&ms)));

    // The answer is kept: with the song gone from disk the kept answer still comes out the same.
    let path = library.item_file(&item.id).unwrap().0;
    fs::remove_file(&path).unwrap();
    assert_eq!(library.audio_info(&item.id, &NoSealer).unwrap(), info);

    // A song with no picture has no thumbnail, and that is remembered.
    fs::write(&path, fs::read(outside.join("tone.wav")).unwrap()).unwrap();
    assert!(matches!(library.thumbnail(&item.id), Err(Error::NotFound)));
    fs::remove_file(&path).unwrap();
    assert!(matches!(library.thumbnail(&item.id), Err(Error::NotFound)), "the second answer comes from the kept note, not the file");

    // Only songs have this.
    library.import(PUBLIC_ROOT, &[png(&outside.join("still.png"), 8, 8)], ImportMode::Copy).unwrap();
    let still = library.list_items(&query(PUBLIC_ROOT, ""), 0, 10).unwrap().items.into_iter().find(|i| i.name == "still.png").unwrap();
    assert!(matches!(library.audio_info(&still.id, &NoSealer), Err(Error::Unsupported)));
    assert!(matches!(library.audio_info("../etc/passwd", &NoSealer), Err(Error::NotFound)));
}

#[test]
fn a_followed_file_remembers_where_it_stopped_and_keeps_it_through_the_trash() {
    let (_tmp, library, outside) = setup();
    library.import(PUBLIC_ROOT, &[fake_mp4(&outside.join("clip.mp4")), png(&outside.join("still.png"), 8, 8)], ImportMode::Copy).unwrap();
    let items = library.list_items(&query(PUBLIC_ROOT, ""), 0, 10).unwrap().items;
    let video = items.iter().find(|i| i.name == "clip.mp4").unwrap().id.clone();
    let still = items.iter().find(|i| i.name == "still.png").unwrap().id.clone();

    // Nothing is followed by default, and a stray save does not turn it on.
    assert_eq!(library.resume_point(&video).unwrap(), None);
    library.save_resume_point(&video, 9_000).unwrap();
    assert_eq!(library.resume_point(&video).unwrap(), None);

    // Following starts at the beginning; saving moves the point; following again keeps it.
    library.set_following(&video, true, None).unwrap();
    assert_eq!(library.resume_point(&video).unwrap(), Some(0));
    library.save_resume_point(&video, 12_345).unwrap();
    library.set_following(&video, true, None).unwrap();
    assert_eq!(library.resume_point(&video).unwrap(), Some(12_345));

    // Only what has a timeline can be followed, and times stay inside a video's range.
    assert!(matches!(library.set_following(&still, true, None), Err(Error::Unsupported)));
    assert!(matches!(library.save_resume_point(&video, u64::MAX), Err(Error::InvalidRequest)));
    assert!(matches!(library.resume_point("nope"), Err(Error::NotFound)));

    // The choice and the point come back with the file from the trash.
    library.delete_item(&video).unwrap();
    let entry = library.list_trash(ZoneKind::Public).unwrap()[0].id.clone();
    library.restore_trash(ZoneKind::Public, &entry).unwrap();
    assert_eq!(library.resume_point(&video).unwrap(), Some(12_345));

    // Stopping forgets the point.
    library.set_following(&video, false, None).unwrap();
    assert_eq!(library.resume_point(&video).unwrap(), None);
}

#[test]
fn an_equalizer_belongs_to_its_file_and_comes_back_from_the_trash() {
    let (_tmp, library, outside) = setup();
    library.import(PUBLIC_ROOT, &[real_wav(&outside.join("song.wav")), png(&outside.join("still.png"), 8, 8)], ImportMode::Copy).unwrap();
    let items = library.list_items(&query(PUBLIC_ROOT, ""), 0, 10).unwrap().items;
    let song = items.iter().find(|i| i.name == "song.wav").unwrap().id.clone();
    let still = items.iter().find(|i| i.name == "still.png").unwrap().id.clone();

    assert_eq!(library.eq_settings(&song).unwrap(), None, "flat by default");
    library.set_eq_settings(&song, Some(r#"{"mode":"pro","simple":[1,0,0]}"#)).unwrap();
    assert_eq!(library.eq_settings(&song).unwrap().as_deref(), Some(r#"{"mode":"pro","simple":[1,0,0]}"#));
    library.set_eq_settings(&song, Some(r#"{"mode":"simple"}"#)).unwrap();
    assert_eq!(library.eq_settings(&song).unwrap().as_deref(), Some(r#"{"mode":"simple"}"#), "saving again replaces it");

    // Only an object, and only a small one; only what has sound.
    assert!(matches!(library.set_eq_settings(&song, Some("[1,2]")), Err(Error::InvalidRequest)));
    assert!(matches!(library.set_eq_settings(&song, Some("not json")), Err(Error::InvalidRequest)));
    let big = format!(r#"{{"x":"{}"}}"#, "a".repeat(9000));
    assert!(matches!(library.set_eq_settings(&song, Some(&big)), Err(Error::InvalidRequest)));
    assert!(matches!(library.set_eq_settings(&still, Some("{}")), Err(Error::Unsupported)));
    assert!(matches!(library.eq_settings("nope"), Err(Error::NotFound)));

    // It travels with the file through the trash.
    library.delete_item(&song).unwrap();
    let entry = library.list_trash(ZoneKind::Public).unwrap()[0].id.clone();
    library.restore_trash(ZoneKind::Public, &entry).unwrap();
    assert_eq!(library.eq_settings(&song).unwrap().as_deref(), Some(r#"{"mode":"simple"}"#));

    library.set_eq_settings(&song, None).unwrap();
    assert_eq!(library.eq_settings(&song).unwrap(), None);
}

#[test]
fn kinds_can_be_left_out_of_a_listing_and_a_gif_is_not_a_plain_image() {
    let (_tmp, library, outside) = setup();
    // A one pixel GIF, small enough to write by hand.
    let gif = outside.join("loop.gif");
    std::fs::write(
        &gif,
        [
            0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 1, 0, 1, 0, 0x80, 0, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0x21, 0xf9, 4, 1, 0, 0, 0, 0, 0x2c, 0, 0, 0, 0, 1, 0, 1, 0,
            0, 2, 2, 0x44, 1, 0, 0x3b,
        ],
    )
    .unwrap();
    library
        .import(
            PUBLIC_ROOT,
            &[png(&outside.join("still.png"), 8, 8), gif, fake_mp4(&outside.join("clip.mp4")), real_wav(&outside.join("song.wav"))],
            ImportMode::Copy,
        )
        .unwrap();
    let names = |hidden: &[&str]| {
        let mut q = query(PUBLIC_ROOT, "");
        q.hidden_kinds = hidden.iter().map(|s| (*s).to_owned()).collect();
        let page = library.list_items(&q, 0, 10).unwrap();
        let mut names: Vec<String> = page.items.into_iter().map(|i| i.name).collect();
        names.sort();
        (names, page.total)
    };
    assert_eq!(names(&[]).1, 4);
    assert_eq!(names(&["image"]).0, vec!["clip.mp4", "loop.gif", "song.wav"], "hiding images leaves GIFs");
    assert_eq!(names(&["gif"]).0, vec!["clip.mp4", "song.wav", "still.png"]);
    assert_eq!(names(&["video", "audio"]).0, vec!["loop.gif", "still.png"]);
    assert_eq!(names(&["image", "gif", "video", "audio"]), (vec![], 0), "the total follows the filter");
    let mut bad = query(PUBLIC_ROOT, "");
    bad.hidden_kinds = vec!["x'; DROP TABLE items; --".into()];
    assert!(matches!(library.list_items(&bad, 0, 10), Err(Error::InvalidRequest)));
}

#[test]
fn a_shuffle_holds_still_for_its_seed_and_changes_with_another() {
    let (_tmp, library, outside) = setup();
    let files: Vec<PathBuf> = (0..40).map(|i| png(&outside.join(format!("p{i:02}.png")), 8 + i, 8)).collect();
    library.import(PUBLIC_ROOT, &files, ImportMode::Copy).unwrap();
    let shuffled = |seed: u64| {
        let mut q = query(PUBLIC_ROOT, "");
        q.sort = SortKey::Shuffle;
        q.seed = seed;
        q
    };
    let by_name = library.list_item_ids(&query(PUBLIC_ROOT, "")).unwrap();
    let one = library.list_item_ids(&shuffled(7)).unwrap();
    assert_eq!(one, library.list_item_ids(&shuffled(7)).unwrap(), "the same seed gives the same order");
    assert_ne!(one, library.list_item_ids(&shuffled(8)).unwrap(), "another seed gives another order");
    assert_ne!(one, by_name, "a shuffle is not the sorted order");
    let mut sorted = one.clone();
    sorted.sort();
    let mut all = by_name.clone();
    all.sort();
    assert_eq!(sorted, all, "it is a permutation: nothing lost, nothing twice");
    // Pages of a shuffle are slices of the same order.
    let paged: Vec<String> = (0..4).flat_map(|p| library.list_items(&shuffled(7), p * 10, 10).unwrap().items.into_iter().map(|i| i.id)).collect();
    assert_eq!(paged, one);
}
