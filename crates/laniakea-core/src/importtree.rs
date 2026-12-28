//! Importing whole folders: what is in them is listed first, so the total is known and the space can be checked
//! before anything is touched, and then brought in one file at a time under the same folders.
//!
//! Links and junctions inside a folder are not followed: they could lead anywhere, or back to where they are.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::library::Library;
use crate::model::{ImportMode, ImportReport, ZoneKind};
use crate::names::{check_name, is_system_file};
use crate::sealer::Sealer;

const MAX_DEPTH: usize = 64;
/// Left free on the library's drive after an import: the index, thumbnails and Windows need room too.
const RESERVE: u64 = 256 * 1024 * 1024;

struct PlannedFolder {
    /// Position in the plan of the folder it goes in; `None` is the folder imported into.
    parent: Option<usize>,
    name: String,
    source: PathBuf,
}

struct PlannedFile {
    folder: Option<usize>,
    source: PathBuf,
    size: u64,
}

/// What an import will bring in. Parents come before their children.
#[derive(Default)]
pub struct ImportPlan {
    folders: Vec<PlannedFolder>,
    files: Vec<PlannedFile>,
    /// Links, and names no folder here can have. Left where they are.
    skipped: u64,
    /// What could not be read.
    failed: u64,
}

impl ImportPlan {
    /// Files the import goes through, those left out included.
    pub fn total(&self) -> u64 {
        self.files.len() as u64 + self.skipped + self.failed
    }

    /// Bytes the library's drive must have free. A move inside one drive takes no more than it already does, except
    /// into a protected zone, where each file is there twice until its sealed copy has been checked.
    fn space_needed(&self, zone: ZoneKind, mode: ImportMode, library: &Path) -> u64 {
        let stays = |file: &&PlannedFile| mode == ImportMode::Copy || !same_volume(&file.source, library);
        let added: u64 = self.files.iter().filter(stays).map(|f| f.size).sum();
        let twice = if zone == ZoneKind::Public { 0 } else { self.files.iter().map(|f| f.size).max().unwrap_or(0) };
        added.saturating_add(twice)
    }

    fn add(&mut self, path: &Path, folder: Option<usize>, depth: usize) {
        let Ok(meta) = fs::metadata(path) else {
            self.failed += 1;
            return;
        };
        if meta.is_file() {
            self.files.push(PlannedFile { folder, source: path.to_owned(), size: meta.len() });
            return;
        }
        let name = path.file_name().and_then(|n| check_name(&n.to_string_lossy()).ok());
        let (Some(name), true) = (name, meta.is_dir() && depth < MAX_DEPTH) else {
            self.skipped += 1;
            return;
        };
        let Ok(entries) = fs::read_dir(path) else {
            self.failed += 1;
            return;
        };
        self.folders.push(PlannedFolder { parent: folder, name, source: path.to_owned() });
        let here = Some(self.folders.len() - 1);
        for entry in entries {
            match entry.and_then(|e| Ok((e.file_type()?, e))) {
                Ok((kind, _)) if kind.is_symlink() => self.skipped += 1,
                // What Windows and macOS leave in a folder to draw it is not the user's.
                Ok((_, entry)) if is_system_file(&entry.file_name().to_string_lossy()) => {}
                Ok((_, entry)) => self.add(&entry.path(), here, depth + 1),
                Err(_) => self.failed += 1,
            }
        }
    }
}

/// Whether both paths are on the same drive. When that cannot be told, they are taken to be on different ones.
fn same_volume(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        matches!((fs::metadata(a), fs::metadata(b)), (Ok(a), Ok(b)) if a.dev() == b.dev())
    }
    #[cfg(not(unix))]
    {
        let drive = |path: &Path| fs::canonicalize(path).ok().and_then(|p| p.components().next().map(|c| c.as_os_str().to_owned()));
        drive(a).is_some_and(|a| Some(a) == drive(b))
    }
}

impl Library {
    /// Lists what importing `paths` (files, and folders with everything in them) would bring in. A folder that holds
    /// the library, or is inside it, is refused: it would be imported into itself.
    pub fn plan_import(&self, paths: &[PathBuf]) -> ImportPlan {
        let mut plan = ImportPlan::default();
        let library = fs::canonicalize(self.root()).ok();
        for path in paths {
            if path.is_dir() {
                let overlaps = match (fs::canonicalize(path).ok(), &library) {
                    (Some(path), Some(library)) => path.starts_with(library) || library.starts_with(&path),
                    _ => true,
                };
                if overlaps {
                    plan.failed += 1;
                    continue;
                }
            }
            plan.add(path, None, 0);
        }
        plan
    }

    /// Fails as [`Error::NoSpace`] when the library's drive has no room for the plan. A drive that does not say how
    /// much it has free is given the benefit of the doubt.
    pub fn check_space(&self, plan: &ImportPlan, zone: ZoneKind, mode: ImportMode) -> Result<()> {
        let needed = plan.space_needed(zone, mode, self.root());
        match fs4::available_space(self.root()) {
            Ok(free) if needed > 0 && free < needed.saturating_add(RESERVE) => Err(Error::NoSpace),
            _ => Ok(()),
        }
    }

    /// Brings a plan into `folder_id` of `zone`, telling `step` what became of each file. An imported folder never
    /// joins one that is already there: it gets a number, as a file with a taken name does.
    pub fn import_plan(&self, zone: ZoneKind, folder_id: &str, plan: &ImportPlan, mode: ImportMode, sealer: &dyn Sealer, step: &mut dyn FnMut(ImportReport)) {
        step(ImportReport { imported: 0, skipped: plan.skipped, failed: plan.failed });
        let mut made: Vec<Option<String>> = Vec::with_capacity(plan.folders.len());
        for folder in &plan.folders {
            let parent = folder.parent.map_or(Some(folder_id), |at| made[at].as_deref());
            made.push(parent.and_then(|parent| self.new_folder(zone, parent, &folder.name).ok()));
        }
        for file in &plan.files {
            let target = file.folder.map_or(Some(folder_id), |at| made[at].as_deref());
            let source = std::slice::from_ref(&file.source);
            let report = match (target, zone) {
                (None, _) => Err(Error::NotFound),
                (Some(target), ZoneKind::Public) => self.import(target, source, mode),
                (Some(target), zone) => self.import_to_zone(zone, target, source, mode, sealer),
            };
            step(report.unwrap_or(ImportReport { imported: 0, skipped: 0, failed: 1 }));
        }
        if mode == ImportMode::Move {
            // Children come after their parents, so backwards each folder is seen once its own are gone. One that
            // still holds something is not removed.
            for folder in plan.folders.iter().rev() {
                let _ = fs::remove_dir(&folder.source);
            }
        }
    }

    fn new_folder(&self, zone: ZoneKind, parent: &str, name: &str) -> Result<String> {
        let mut wanted = name.to_owned();
        for n in 2..10_000 {
            let made = match zone {
                ZoneKind::Public if self.folder_on_disk(parent, &wanted)? => Err(Error::NameTaken),
                ZoneKind::Public => self.create_folder(parent, &wanted),
                zone => self.create_zone_folder(zone, parent, &wanted),
            };
            match made {
                Err(Error::NameTaken) => wanted = format!("{name} ({n})"),
                done => return done,
            }
        }
        Err(Error::NameTaken)
    }

    /// Whether Public has a directory of that name the index may not know about yet.
    fn folder_on_disk(&self, parent: &str, name: &str) -> Result<bool> {
        Ok(self.folder_dir(&self.db(), parent)?.join(name).exists())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{PUBLIC_ROOT, root_of};
    use crate::model::{FolderNode, ItemKind, ItemQuery, SortKey};
    use crate::sealer::testing::FakeSealer;
    use crate::zones::ZoneRegistry;
    use std::sync::Mutex;

    fn library() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open_with(&dir.path().join("library"), Box::new(crate::InProcessDecoder)).unwrap();
        ZoneRegistry::load(&library.layout).unwrap().add(&library.layout, ZoneKind::Private).unwrap();
        library.open_zone(ZoneKind::Private, &[1; 32]).unwrap();
        (dir, library)
    }

    /// A trip with a photo, a file of an unknown type, a hidden file, an empty folder and what Windows adds.
    fn trip(dir: &Path) -> PathBuf {
        let root = dir.join("Trip 1.2");
        fs::create_dir_all(root.join("day one/raw")).unwrap();
        fs::create_dir_all(root.join("empty")).unwrap();
        image::DynamicImage::new_rgb8(4, 3).save(root.join("day one/a.png")).unwrap();
        fs::write(root.join("day one/raw/scene.blend"), b"BLENDER").unwrap();
        fs::write(root.join(".plan"), b"x").unwrap();
        fs::write(root.join("desktop.ini"), b"[.ShellClassInfo]").unwrap();
        root
    }

    fn run(library: &Library, zone: ZoneKind, paths: &[PathBuf], mode: ImportMode) -> (u64, u64, u64) {
        let plan = library.plan_import(paths);
        let mut sum = (0, 0, 0);
        library.import_plan(zone, root_of(zone), &plan, mode, &FakeSealer(Mutex::new(0)), &mut |r| {
            sum = (sum.0 + r.imported, sum.1 + r.skipped, sum.2 + r.failed);
        });
        assert_eq!(plan.total(), sum.0 + sum.1 + sum.2, "every file is accounted for");
        sum
    }

    fn names(nodes: &[FolderNode]) -> Vec<String> {
        nodes.iter().flat_map(|n| std::iter::once(n.name.clone()).chain(names(&n.children).into_iter().map(move |c| format!("{}/{c}", n.name)))).collect()
    }

    fn folders(library: &Library, zone: ZoneKind) -> Vec<String> {
        let root = library.zone_tree(zone).unwrap_or_else(|_| library.tree().unwrap().remove(0));
        let mut out = names(&root.children);
        out.sort();
        out
    }

    #[test]
    fn a_folder_arrives_with_its_structure_and_every_kind_of_file() {
        for zone in [ZoneKind::Public, ZoneKind::Private] {
            let (dir, library) = library();
            let source = trip(dir.path());
            assert_eq!(run(&library, zone, std::slice::from_ref(&source), ImportMode::Copy), (3, 0, 0), "{zone:?}");
            let tree = ["Trip 1.2", "Trip 1.2/day one", "Trip 1.2/day one/raw", "Trip 1.2/empty"];
            assert_eq!(folders(&library, zone), tree, "{zone:?}");
            assert!(source.join("day one/a.png").exists(), "a copy leaves the originals");

            // A second time it gets a number instead of mixing with the first.
            assert_eq!(run(&library, zone, &[source], ImportMode::Copy).0, 3);
            assert!(folders(&library, zone).contains(&"Trip 1.2 (2)/day one/raw".to_owned()));
        }
    }

    #[test]
    fn an_unknown_type_is_kept_as_a_plain_file() {
        let (dir, library) = library();
        let source = dir.path().join("scene.blend");
        fs::write(&source, b"BLENDER").unwrap();
        run(&library, ZoneKind::Public, &[source], ImportMode::Copy);
        let query = ItemQuery {
            folder_id: PUBLIC_ROOT.into(),
            text: String::new(),
            tags: vec![],
            any_tags: vec![],
            hidden_kinds: vec![],
            sort: SortKey::Name,
            seed: 0,
            deep: false,
        };
        let items = library.list_items(&query, 0, 10).unwrap().items;
        assert_eq!((items[0].name.as_str(), items[0].kind), ("scene.blend", ItemKind::File));
        // Its content is never handed to the window as something to show.
        assert!(library.item_file(&items[0].id).is_err());
        assert!(library.thumbnail(&items[0].id).is_err());
        let hidden = ItemQuery { hidden_kinds: vec!["file".into()], ..query };
        assert_eq!(library.list_items(&hidden, 0, 10).unwrap().total, 0);
    }

    #[test]
    fn a_move_takes_the_folder_away_only_once_it_is_empty() {
        let (dir, library) = library();
        let source = trip(dir.path());
        assert_eq!(run(&library, ZoneKind::Private, std::slice::from_ref(&source), ImportMode::Move), (3, 0, 0));
        assert!(!source.join("day one").exists() && !source.join("empty").exists());
        assert!(source.join("desktop.ini").exists(), "what was not imported stays, and so does its folder");
    }

    #[test]
    fn the_library_is_never_imported_into_itself() {
        let (dir, library) = library();
        assert_eq!(run(&library, ZoneKind::Public, &[dir.path().to_owned()], ImportMode::Move), (0, 0, 1));
        assert_eq!(run(&library, ZoneKind::Public, &[library.root().join("Public")], ImportMode::Move), (0, 0, 1));
        assert!(library.root().join("Public").exists());
    }

    #[test]
    fn an_import_that_does_not_fit_is_refused_before_it_starts() {
        let (dir, library) = library();
        let file = |size| ImportPlan { files: vec![PlannedFile { folder: None, source: dir.path().to_owned(), size }], ..ImportPlan::default() };
        let huge = file(u64::MAX / 2);
        assert!(matches!(library.check_space(&huge, ZoneKind::Public, ImportMode::Copy), Err(Error::NoSpace)));
        // A move on the same drive needs nothing more in Public, and room for a sealed copy in a zone.
        assert!(library.check_space(&huge, ZoneKind::Public, ImportMode::Move).is_ok());
        assert!(matches!(library.check_space(&huge, ZoneKind::Private, ImportMode::Move), Err(Error::NoSpace)));
    }

    #[cfg(unix)]
    #[test]
    fn links_inside_a_folder_are_not_followed() {
        let (dir, library) = library();
        let source = trip(dir.path());
        std::os::unix::fs::symlink(dir.path(), source.join("loop")).unwrap();
        assert_eq!(run(&library, ZoneKind::Public, &[source], ImportMode::Copy), (3, 1, 0));
    }
}
