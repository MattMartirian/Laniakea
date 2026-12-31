//! Importing whole folders: what is in them is listed first, so the total is known and the space can be checked
//! before anything is touched, and then brought in as one transfer (`transfer.rs`) under the same folders.
//!
//! Links and junctions inside a folder are not followed: they could lead anywhere, or back to where they are.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::library::Library;
use crate::model::{ImportMode, ImportReport, ZoneKind};
use crate::names::{check_name, is_system_file};
use crate::sealer::Sealer;
use crate::transfer::{FolderSource, Incoming, NewFolder, Order, Origin, Place, Step, Stopped, check_access};
use crate::watch::{Told, Watch};

const MAX_DEPTH: usize = 64;
/// Left free on the library's drive after an import: the index, thumbnails and Windows need room too.
const RESERVE: u64 = 256 * 1024 * 1024;

struct PlannedFile {
    folder: Option<usize>,
    source: PathBuf,
    size: u64,
}

/// What an import will bring in. Parents come before their children.
#[derive(Default)]
pub struct ImportPlan {
    folders: Vec<NewFolder>,
    files: Vec<PlannedFile>,
    /// Links, and names no folder here can have. Left where they are.
    skipped: u64,
    /// What could not be read, by name.
    unreadable: Vec<String>,
}

impl ImportPlan {
    /// Files the import goes through, those left out included.
    pub fn total(&self) -> u64 {
        self.files.len() as u64 + self.skipped + self.unreadable.len() as u64
    }

    /// The size of all the files.
    pub fn bytes(&self) -> u64 {
        self.files.iter().map(|file| file.size).sum()
    }

    /// Bytes the import takes on the library's drive while it runs. Only a move to Public inside one drive takes none:
    /// everywhere else the originals stay until all the copies are there.
    pub fn space_needed(&self, zone: ZoneKind, mode: ImportMode, library: &Path) -> u64 {
        let copied = |file: &&PlannedFile| zone != ZoneKind::Public || mode == ImportMode::Copy || !same_volume(&file.source, library);
        self.files.iter().filter(copied).map(|f| f.size).sum()
    }

    fn add(&mut self, path: &Path, folder: Option<usize>, depth: usize) {
        let Ok(meta) = fs::metadata(path) else {
            self.unreadable.push(shown_name(path));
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
            self.unreadable.push(shown_name(path));
            return;
        };
        self.folders.push(NewFolder { parent: folder, name, place: Place::New, source: FolderSource::Disk(path.to_owned()) });
        let here = Some(self.folders.len() - 1);
        for entry in entries {
            match entry.and_then(|e| Ok((e.file_type()?, e))) {
                Ok((kind, _)) if kind.is_symlink() => self.skipped += 1,
                // What Windows and macOS leave in a folder to draw it is not the user's.
                Ok((_, entry)) if is_system_file(&entry.file_name().to_string_lossy()) => {}
                Ok((_, entry)) => self.add(&entry.path(), here, depth + 1),
                Err(_) => self.unreadable.push(shown_name(path)),
            }
        }
    }
}

fn shown_name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

/// Whether both paths are on the same drive. When that cannot be told, they are taken to be on different ones.
pub(crate) fn same_volume(a: &Path, b: &Path) -> bool {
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
                    plan.unreadable.push(shown_name(path));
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
        if self.space_missing(plan.space_needed(zone, mode, self.root())) > 0 { Err(Error::NoSpace) } else { Ok(()) }
    }

    /// How many bytes the library's drive lacks to take `needed` more and still have some to spare.
    pub fn space_missing(&self, needed: u64) -> u64 {
        match fs4::available_space(self.root()) {
            Ok(free) if needed > 0 => needed.saturating_add(RESERVE).saturating_sub(free),
            _ => 0,
        }
    }

    /// The names of the files that cannot come, as far as can be told without copying them.
    pub fn blocked_files(&self, plan: &ImportPlan, mode: ImportMode) -> Vec<String> {
        let refused = |file: &&PlannedFile| {
            let path = &file.source;
            check_name(&shown_name(path)).is_err() || check_access(path, mode == ImportMode::Move).is_err()
        };
        plan.unreadable.iter().cloned().chain(plan.files.iter().filter(refused).map(|file| shown_name(&file.source))).collect()
    }

    /// Brings a plan into a folder: all of it, or nothing when a file cannot come and `leave_out` does not
    /// allow going on without it. `watch` is told as each file is dealt with. Returns how many originals of a move could
    /// not be deleted.
    ///
    /// An imported folder never joins one that is already there: it gets a number, as a file with a taken name does.
    pub fn import_plan(
        &self,
        folder_id: &str,
        plan: ImportPlan,
        mode: ImportMode,
        leave_out: bool,
        sealer: &dyn Sealer,
        watch: &mut dyn Watch<ImportReport>,
    ) -> std::result::Result<u64, Stopped> {
        self.refuse_file_vault(folder_id)?;
        if let (Some(name), false) = (plan.unreadable.first(), leave_out) {
            return Err(Stopped { error: Error::Unsupported, file: Some(name.clone()) });
        }
        watch.step(ImportReport { imported: 0, skipped: plan.skipped, failed: plan.unreadable.len() as u64 });
        let order = Order {
            zone: self.zone_of_folder(folder_id),
            folder_id: folder_id.to_owned(),
            folders: plan.folders,
            files: plan.files.into_iter().map(|file| Incoming { folder: file.folder, origin: Origin::Outside(file.source), size: file.size }).collect(),
            moves: mode == ImportMode::Move,
            leave_out,
            only_id: None,
        };
        let how = |what| match what {
            Step::Ready => ImportReport { imported: 1, ..Default::default() },
            Step::LeftOut(Error::Unsupported | Error::InvalidName | Error::NotProcessable) => ImportReport { skipped: 1, ..Default::default() },
            Step::LeftOut(_) => ImportReport { failed: 1, ..Default::default() },
        };
        let done = self.transfer_all(&order, sealer, &mut Told { to: watch, how })?;
        Ok(done.kept)
    }

    /// Imports loose files, leaving out the ones that cannot come.
    pub(crate) fn import_files(&self, folder_id: &str, paths: &[impl AsRef<Path>], mode: ImportMode, sealer: &dyn Sealer) -> Result<ImportReport> {
        let mut plan = ImportPlan::default();
        for path in paths.iter().map(AsRef::as_ref) {
            match fs::metadata(path) {
                Ok(meta) if meta.is_file() => plan.files.push(PlannedFile { folder: None, source: path.to_owned(), size: meta.len() }),
                Ok(_) => plan.skipped += 1,
                Err(_) => plan.unreadable.push(shown_name(path)),
            }
        }
        let mut sum = ImportReport::default();
        self.import_plan(folder_id, plan, mode, true, sealer, &mut |r: ImportReport| {
            sum.imported += r.imported;
            sum.skipped += r.skipped;
            sum.failed += r.failed;
        })
        .map_err(|stopped| stopped.error)?;
        Ok(sum)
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
        let total = plan.total();
        library
            .import_plan(root_of(zone), plan, mode, true, &FakeSealer(Mutex::new(0)), &mut |r: ImportReport| {
                sum = (sum.0 + r.imported, sum.1 + r.skipped, sum.2 + r.failed);
            })
            .unwrap();
        assert_eq!(total, sum.0 + sum.1 + sum.2, "every file is accounted for");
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
