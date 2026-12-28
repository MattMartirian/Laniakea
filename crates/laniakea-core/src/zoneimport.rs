//! Folders and imports inside an open protected zone (docs/protected-zones.md, step 5).
//!
//! A zone's folders, names and tags live only in its encrypted index. Its files are sealed by the key guardian
//! (through [`Sealer`]) and stored under random names, so nothing on disk says what a file is or what it is
//! called. A moved original is only deleted after the sealed copy has been opened again and matched (INV-D4).

use std::fs;
use std::io::{Read, Seek};
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::{Error, Result};
use crate::ids;
use crate::library::Library;
use crate::media;
use crate::model::{ImportMode, ImportReport, ItemKind, VaultId, ZoneKind};
use crate::names::check_name;
use crate::sealed::SealedReader;
use crate::sealer::{SealStream, Sealer};
use crate::zones::ZoneRegistry;

impl Library {
    /// Runs `f` on the index of an open zone. A locked zone is [`Error::Locked`].
    pub(crate) fn with_zone<T>(&self, kind: ZoneKind, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let zones = self.zones.read().unwrap_or_else(|p| p.into_inner());
        let conn = zones.get(&kind).ok_or(Error::Locked)?.lock().unwrap_or_else(|p| p.into_inner());
        f(&conn)
    }

    /// The protected zones that are open, in a fixed order.
    pub fn open_kinds(&self) -> Vec<ZoneKind> {
        let mut open: Vec<ZoneKind> = self.zones.read().unwrap_or_else(|p| p.into_inner()).keys().copied().collect();
        open.sort_unstable();
        open
    }

    /// The zone of what a folder holds: that of a zone root, or of a folder found in an open zone's index. A folder with
    /// a password of its own is a zone apart, open or not. Anything else is Public (an id from a zone that is not
    /// open is not found, which is the same as not existing).
    pub fn zone_of_folder(&self, id: &str) -> ZoneKind {
        self.find_folder(id).map_or(ZoneKind::Public, |(zone, vault)| match VaultId::parse(id) {
            Some(own) if vault => ZoneKind::Vault(own),
            _ => zone,
        })
    }

    /// The zone a folder itself is in: where its name is, and from where it is moved or deleted. It only differs from
    /// [`Library::zone_of_folder`] for one with a password of its own.
    pub fn zone_holding_folder(&self, id: &str) -> ZoneKind {
        self.find_folder(id).map_or(ZoneKind::Public, |(zone, _)| zone)
    }

    /// The index that has a folder among others, and whether the folder has a password of its own.
    fn find_folder(&self, id: &str) -> Option<(ZoneKind, bool)> {
        for kind in [ZoneKind::Private, ZoneKind::Hidden] {
            if id == ids::root_id(kind) {
                return Some((kind, false));
            }
        }
        let own = VaultId::parse(id)?;
        let sources = self.open_kinds().into_iter().chain([ZoneKind::Public]).filter(|zone| *zone != ZoneKind::Vault(own));
        for zone in sources {
            let found = self.with_index(zone, |c| Ok(c.query_row("SELECT vault > 0 FROM folders WHERE id = ?1", [id], |r| r.get(0)).optional()?));
            if let Ok(Some(vault)) = found {
                return Some((zone, vault));
            }
        }
        None
    }

    /// A closed zone reads as a folder that is not there: asking about it never confirms it exists.
    pub(crate) fn not_there<T>(result: Result<T>) -> Result<T> {
        result.map_err(|e| if matches!(e, Error::Locked) { Error::NotFound } else { e })
    }

    /// Runs `f` on the index that holds `zone`'s data: the Public database, or an open zone's encrypted one.
    pub(crate) fn with_index<T>(&self, zone: ZoneKind, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        match zone {
            ZoneKind::Public => f(&self.db()),
            zone => self.with_zone(zone, f),
        }
    }

    /// Runs `f` on the index that holds an item, whichever zone that is.
    pub(crate) fn with_item<T>(&self, id: &str, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        Self::not_there(self.with_index(self.zone_of_item(id), f))
    }

    /// The open zone that holds item `id`, or Public when none does.
    pub fn zone_of_item(&self, id: &str) -> ZoneKind {
        for kind in self.open_kinds() {
            if ids::is_valid_id(id) && self.with_zone(kind, |c| Ok(Self::item_wrapped_key(c, id).is_ok())).unwrap_or(false) {
                return kind;
            }
        }
        ZoneKind::Public
    }

    pub(crate) fn item_wrapped_key(conn: &Connection, id: &str) -> Result<Vec<u8>> {
        let key: Option<Vec<u8>> = conn.query_row("SELECT wrapped_key FROM items WHERE id = ?1", [id], |r| r.get(0))?;
        key.ok_or(Error::NotFound)
    }

    pub(crate) fn zone_dir_name(&self, kind: ZoneKind) -> Result<String> {
        if let ZoneKind::Vault(id) = kind {
            return Ok(id.to_string());
        }
        Ok(ZoneRegistry::load(&self.layout)?.find(kind).ok_or(Error::NotFound)?.dir.clone())
    }

    /// The decrypted bytes of a picture of an open zone, for the media worker, and their content type. Held in memory only for as long
    /// as the caller keeps them; nothing is written to disk.
    pub fn zone_item_file(&self, kind: ZoneKind, id: &str, sealer: &dyn Sealer) -> Result<(zeroize::Zeroizing<Vec<u8>>, &'static str)> {
        let (reader, mime) = self.zone_item_reader(kind, id, sealer)?;
        if !mime.starts_with("image/") {
            return Err(Error::Unsupported);
        }
        Ok((reader.read_all(media::MAX_FILE)?, mime))
    }

    /// Reads an item of an open zone a piece at a time, whatever its size, and tells its content type. Only for what the
    /// viewer can show or play.
    pub fn zone_item_reader<S: Sealer>(&self, kind: ZoneKind, id: &str, sealer: S) -> Result<(SealedReader<S>, &'static str)> {
        let mut reader = self.open_sealed(kind, id, sealer)?;
        let mut head = Vec::with_capacity(16);
        reader.by_ref().take(16).read_to_end(&mut head)?;
        reader.rewind()?;
        let name: String = self.with_zone(kind, |c| Ok(c.query_row("SELECT file_name FROM items WHERE id = ?1", [id], |r| r.get(0))?))?;
        let mime = crate::query::sniff_viewable(Path::new(&name), &head).ok_or(Error::Unsupported)?;
        Ok((reader, mime))
    }

    /// The decrypted bytes of an item of any kind.
    #[cfg(test)]
    pub(crate) fn open_zone_item(&self, kind: ZoneKind, id: &str, sealer: &dyn Sealer) -> Result<zeroize::Zeroizing<Vec<u8>>> {
        self.open_sealed(kind, id, sealer)?.read_all(media::MAX_FILE)
    }

    /// An item's thumbnail from an open zone: made on first request from the decrypted original, then kept
    /// sealed next to it. A video has none until the player supplies a frame.
    pub fn zone_thumbnail(&self, kind: ZoneKind, id: &str, sealer: &dyn Sealer) -> Result<(Vec<u8>, &'static str)> {
        let data = match self.read_thumb(kind, id, sealer) {
            Err(Error::Io(std::io::ErrorKind::NotFound)) => {
                let made = match Self::not_there(self.with_zone(kind, |c| Self::kind_of(c, id)))? {
                    ItemKind::Image => self.decoder.thumbnail(self.zone_item_file(kind, id, sealer)?.0.to_vec(), media::THUMB_EDGE)?.1,
                    ItemKind::Audio => self.zone_audio_cover(kind, id, sealer)?,
                    _ => return Err(Error::NotFound),
                };
                self.write_thumb(kind, id, &made, sealer)?;
                made
            }
            found => found?,
        };
        let mime = media::thumb_mime(&data[..data.len().min(8)]);
        Ok((data, mime))
    }

    pub(crate) fn kind_of(conn: &Connection, id: &str) -> Result<ItemKind> {
        let kind: String = conn.query_row("SELECT kind FROM items WHERE id = ?1", [id], |r| r.get(0))?;
        ItemKind::parse(&kind).ok_or(Error::Database)
    }

    /// The thumbnail kept of an item of any zone. One that has none is an `Io` error, not found.
    pub(crate) fn read_thumb(&self, zone: ZoneKind, id: &str, sealer: &dyn Sealer) -> Result<Vec<u8>> {
        if !ids::is_valid_id(id) {
            return Err(Error::NotFound);
        }
        if zone == ZoneKind::Public {
            return Ok(fs::read(self.layout.thumb_path(id))?);
        }
        let wrapped = Self::not_there(self.with_zone(zone, |c| Self::item_wrapped_key(c, id)))?;
        let sealed = fs::read(self.layout.zone_thumb(&self.zone_dir_name(zone)?, id))?;
        sealer.open(zone, id, SealStream::Thumbnail, &wrapped, &sealed)
    }

    /// Keeps `data` as the thumbnail of an item of any zone.
    pub(crate) fn write_thumb(&self, zone: ZoneKind, id: &str, data: &[u8], sealer: &dyn Sealer) -> Result<()> {
        if zone == ZoneKind::Public {
            return media::store_thumbnail(&self.layout.thumb_path(id), data);
        }
        let wrapped = Self::not_there(self.with_zone(zone, |c| Self::item_wrapped_key(c, id)))?;
        let sealed = sealer.seal(zone, id, SealStream::Thumbnail, &wrapped, data)?;
        media::store_thumbnail(&self.layout.zone_thumb(&self.zone_dir_name(zone)?, id), &sealed)
    }

    fn zone_folder_exists(conn: &Connection, id: &str) -> Result<bool> {
        let found: Option<i32> = conn.query_row("SELECT 1 FROM folders WHERE id = ?1", [id], |r| r.get(0)).optional()?;
        Ok(found.is_some())
    }

    /// Creates a folder inside an open zone. It exists only in the index: there is no directory for it.
    pub fn create_zone_folder(&self, kind: ZoneKind, parent_id: &str, name: &str) -> Result<String> {
        self.refuse_file_vault(parent_id)?;
        let name = check_name(name)?;
        self.unsettle();
        self.with_zone(kind, |conn| {
            if !Self::zone_folder_exists(conn, parent_id)? {
                return Err(Error::NotFound);
            }
            let taken: Option<i32> =
                conn.query_row("SELECT 1 FROM folders WHERE parent_id = ?1 AND name = ?2 COLLATE NOCASE", params![parent_id, name], |r| r.get(0)).optional()?;
            if taken.is_some() {
                return Err(Error::NameTaken);
            }
            let id = ids::new_id();
            conn.execute("INSERT INTO folders (id, parent_id, name) VALUES (?1, ?2, ?3)", params![id, parent_id, name])?;
            Ok(id)
        })
    }

    /// Imports files into a folder of an open zone, sealing each one.
    pub fn import_to_zone(&self, kind: ZoneKind, folder_id: &str, paths: &[impl AsRef<Path>], mode: ImportMode, sealer: &dyn Sealer) -> Result<ImportReport> {
        if kind == ZoneKind::Public {
            return Err(Error::InvalidRequest);
        }
        self.import_files(folder_id, paths, mode, sealer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::root_of;
    use crate::layout::Layout;
    use crate::sealer::testing::{BrokenSealer, FakeSealer};
    use std::sync::Mutex;

    fn png() -> Vec<u8> {
        let mut bytes = Vec::new();
        image::DynamicImage::new_rgb8(4, 3).write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
        bytes
    }

    fn setup() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open_with(dir.path(), Box::new(crate::InProcessDecoder)).unwrap();
        let layout = Layout::new(dir.path());
        ZoneRegistry::load(&layout).unwrap().add(&layout, ZoneKind::Private).unwrap();
        library.open_zone(ZoneKind::Private, &[1; 32]).unwrap();
        (dir, library)
    }

    fn all_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                all_files(&path, out);
            } else {
                out.push(path);
            }
        }
    }

    #[test]
    fn an_imported_file_is_sealed_under_a_random_name_and_named_only_in_the_index() {
        let (dir, library) = setup();
        let source = tempfile::tempdir().unwrap();
        fs::write(source.path().join("secret-holiday.png"), png()).unwrap();
        let folder = library.create_zone_folder(ZoneKind::Private, root_of(ZoneKind::Private), "secret-album").unwrap();
        let sealer = FakeSealer(Mutex::new(0));
        let report = library.import_to_zone(ZoneKind::Private, &folder, &[source.path().join("secret-holiday.png")], ImportMode::Copy, &sealer).unwrap();
        assert_eq!((report.imported, report.skipped, report.failed), (1, 0, 0));
        // The original is untouched by a copy.
        assert!(source.path().join("secret-holiday.png").exists());

        library.close_zone(ZoneKind::Private);
        let mut files = Vec::new();
        all_files(dir.path(), &mut files);
        let mut disk = Vec::new();
        for path in &files {
            disk.extend(path.to_string_lossy().as_bytes());
            disk.extend(fs::read(path).unwrap());
        }
        for canary in [&b"secret-holiday"[..], b"secret-album", b"\x89PNG"] {
            assert!(!disk.windows(canary.len()).any(|w| w == canary), "{}", String::from_utf8_lossy(canary));
        }
        assert!(files.iter().any(|p| p.to_string_lossy().contains("data")));
    }

    #[test]
    fn a_move_deletes_the_original_only_after_the_sealed_copy_matches() {
        let (_dir, library) = setup();
        let source = tempfile::tempdir().unwrap();
        let path = source.path().join("a.png");
        fs::write(&path, png()).unwrap();
        let sealer = FakeSealer(Mutex::new(0));
        let root = root_of(ZoneKind::Private);
        library.import_to_zone(ZoneKind::Private, root, &[&path], ImportMode::Move, &sealer).unwrap();
        assert!(!path.exists());

        // A sealer whose output does not open again must leave the original where it was.
        let broken = BrokenSealer(FakeSealer(Mutex::new(0)));
        fs::write(&path, png()).unwrap();
        let report = library.import_to_zone(ZoneKind::Private, root, &[&path], ImportMode::Move, &broken).unwrap();
        assert_eq!((report.imported, report.failed), (0, 1));
        assert!(path.exists(), "the original survives a failed seal");
    }

    #[test]
    fn same_names_get_numbers() {
        let (_dir, library) = setup();
        let source = tempfile::tempdir().unwrap();
        let a = source.path().join("a.png");
        fs::write(&a, png()).unwrap();
        let sealer = FakeSealer(Mutex::new(0));
        let root = root_of(ZoneKind::Private);
        let report = library.import_to_zone(ZoneKind::Private, root, &[a.clone(), a], ImportMode::Copy, &sealer).unwrap();
        assert_eq!((report.imported, report.skipped), (2, 0));
        let names: Vec<String> = library
            .with_zone(ZoneKind::Private, |c| {
                Ok(c.prepare("SELECT file_name FROM items ORDER BY file_name")
                    .unwrap()
                    .query_map([], |r| r.get(0))
                    .unwrap()
                    .collect::<std::result::Result<_, _>>()
                    .unwrap())
            })
            .unwrap();
        assert_eq!(names.len(), 2);
        assert_ne!(names[0], names[1]);
    }

    #[test]
    fn an_item_reads_back_and_its_thumbnail_is_kept_sealed() {
        let (dir, library) = setup();
        let source = tempfile::tempdir().unwrap();
        let a = source.path().join("a.png");
        fs::write(&a, png()).unwrap();
        let sealer = FakeSealer(Mutex::new(0));
        library.import_to_zone(ZoneKind::Private, root_of(ZoneKind::Private), &[&a], ImportMode::Copy, &sealer).unwrap();
        let id = library.with_zone(ZoneKind::Private, |c| Ok(c.query_row("SELECT id FROM items", [], |r| r.get::<_, String>(0)).unwrap())).unwrap();

        assert_eq!(library.zone_of_item(&id), ZoneKind::Private);
        assert_eq!(library.zone_of_item(&"0".repeat(32)), ZoneKind::Public);
        let (bytes, mime) = library.zone_item_file(ZoneKind::Private, &id, &sealer).unwrap();
        assert_eq!((bytes.as_slice(), mime), (png().as_slice(), "image/png"));
        let (thumb, thumb_mime) = library.zone_thumbnail(ZoneKind::Private, &id, &sealer).unwrap();
        assert!(!thumb.is_empty() && thumb_mime.starts_with("image/"));
        // The second time it comes from the sealed copy and is the same.
        assert_eq!(library.zone_thumbnail(ZoneKind::Private, &id, &sealer).unwrap().0, thumb);
        let mut files = Vec::new();
        all_files(&dir.path().join(ZoneRegistry::load(&Layout::new(dir.path())).unwrap().find(ZoneKind::Private).unwrap().dir.clone()), &mut files);
        let sealed_thumb = files.iter().find(|p| p.to_string_lossy().contains("thumbs")).expect("a sealed thumbnail on disk");
        assert_ne!(fs::read(sealed_thumb).unwrap(), thumb);
        // Not through the Public paths, and not once the zone is closed.
        assert!(library.item_file(&id).is_err() && library.thumbnail(&id).is_err());
        library.close_zone(ZoneKind::Private);
        assert!(matches!(library.zone_item_file(ZoneKind::Private, &id, &sealer), Err(Error::NotFound)));
        assert!(matches!(library.zone_thumbnail(ZoneKind::Private, &id, &sealer), Err(Error::NotFound)));
    }

    /// One second of silence.
    fn wav() -> Vec<u8> {
        let mut bytes = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data".to_vec();
        bytes.extend(16_000u32.to_le_bytes());
        bytes.resize(bytes.len() + 16_000, 0);
        let riff = bytes.len() as u32 - 8;
        bytes[4..8].copy_from_slice(&riff.to_le_bytes());
        bytes
    }

    #[test]
    fn a_song_and_a_video_live_in_a_zone_and_nothing_beside_them_says_what_they_are() {
        let (dir, library) = setup();
        let source = tempfile::tempdir().unwrap();
        let (song, clip) = (source.path().join("song.wav"), source.path().join("clip.mp4"));
        fs::write(&song, wav()).unwrap();
        fs::write(&clip, [&b"\0\0\0\x18ftypisom"[..], &[7; 200_000]].concat()).unwrap();
        let sealer = FakeSealer(Mutex::new(0));
        let zone = ZoneKind::Private;
        let report = library.import_to_zone(zone, root_of(zone), &[&song, &clip], ImportMode::Copy, &sealer).unwrap();
        assert_eq!((report.imported, report.skipped), (2, 0));
        let id = |kind: &str| library.with_zone(zone, |c| Ok(c.query_row("SELECT id FROM items WHERE kind = ?1", [kind], |r| r.get::<_, String>(0))?)).unwrap();
        let (song, clip) = (id("audio"), id("video"));

        let (mut reader, mime) = library.zone_item_reader(zone, &clip, &sealer).unwrap();
        reader.seek(std::io::SeekFrom::Start(199_999)).unwrap();
        let mut rest = Vec::new();
        reader.read_to_end(&mut rest).unwrap();
        assert_eq!((mime, rest.as_slice(), reader.len()), ("video/mp4", &[7; 13][..], 200_012));

        assert_eq!(library.zone_item_reader(zone, &song, &sealer).unwrap().1, "audio/wav");
        let info = library.audio_info(&song, &sealer).unwrap();
        assert_eq!(library.audio_info(&song, &crate::NoSealer).unwrap(), info, "kept, so the song is not opened again");
        for _ in 0..2 {
            assert!(matches!(library.zone_thumbnail(zone, &song, &sealer), Err(Error::NotFound)), "no cover");
        }
        // A video has none until the player draws it, and the one a new frame replaces comes back.
        assert!(matches!(library.zone_thumbnail(zone, &clip, &sealer), Err(Error::NotFound)));
        library.set_item_thumbnail(&clip, png(), &sealer).unwrap();
        let first = library.zone_thumbnail(zone, &clip, &sealer).unwrap().0;
        let mut other = Vec::new();
        image::DynamicImage::new_rgb8(9, 9).write_to(&mut std::io::Cursor::new(&mut other), image::ImageFormat::Png).unwrap();
        library.set_item_thumbnail(&clip, other, &sealer).unwrap();
        assert_ne!(library.zone_thumbnail(zone, &clip, &sealer).unwrap().0, first);
        library.restore_thumbnail(&clip, &sealer).unwrap();
        assert_eq!(library.zone_thumbnail(zone, &clip, &sealer).unwrap().0, first);
        assert!(matches!(library.restore_thumbnail(&clip, &sealer), Err(Error::NotFound)));

        let mut files = Vec::new();
        all_files(&dir.path().join(library.zone_dir_name(zone).unwrap()), &mut files);
        assert!(files.iter().all(|f| f.extension().is_none_or(|e| e == "db" || e == "hdr" || e == "db-wal" || e == "db-shm")), "{files:?}");
        let mut public = Vec::new();
        all_files(&library.layout.index_dir().join("thumbs"), &mut public);
        assert!(public.is_empty(), "nothing of a zone goes where Public keeps its own");
    }

    #[test]
    fn what_is_imported_to_a_zone_is_listed_from_that_zone_only() {
        use crate::model::{ItemQuery, SortKey};
        let (_dir, library) = setup();
        let source = tempfile::tempdir().unwrap();
        let a = source.path().join("a.png");
        fs::write(&a, png()).unwrap();
        let sealer = FakeSealer(Mutex::new(0));
        let root = root_of(ZoneKind::Private);
        let folder = library.create_zone_folder(ZoneKind::Private, root, "album").unwrap();
        library.import_to_zone(ZoneKind::Private, &folder, &[&a], ImportMode::Copy, &sealer).unwrap();
        let query = |folder_id: &str| ItemQuery {
            folder_id: folder_id.to_owned(),
            text: String::new(),
            tags: vec![],
            any_tags: vec![],
            hidden_kinds: vec![],
            sort: SortKey::Name,
            seed: 0,
            deep: false,
        };

        let page = library.list_items(&query(&folder), 0, 50).unwrap();
        assert_eq!(page.total, 1);
        assert_eq!((page.items[0].zone, page.items[0].name.as_str()), (ZoneKind::Private, "a.png"));
        assert_eq!(library.list_item_ids(&query(&folder)).unwrap().len(), 1);
        assert_eq!(library.list_shapes(&query(&folder)).unwrap().len(), 1);
        assert_eq!(library.list_items(&query(root), 0, 50).unwrap().total, 0, "the root holds no items itself");
        let tree = library.zone_tree(ZoneKind::Private).unwrap();
        assert!(tree.zone_root && !tree.locked && tree.zone == ZoneKind::Private);
        assert_eq!((tree.children[0].name.as_str(), tree.children[0].count, tree.children[0].zone), ("album", Some(1), ZoneKind::Private));
        assert!(library.tree().unwrap().iter().all(|n| n.zone != ZoneKind::Private || n.locked), "the shared tree never shows a zone's folders");
        assert!(matches!(library.zone_tree(ZoneKind::Hidden), Err(Error::Locked)));
        // Public never sees it, whatever it asks for.
        assert_eq!(library.list_items(&query(crate::PUBLIC_ROOT), 0, 50).unwrap().total, 0);
        assert_eq!(library.list_items(&query("root"), 0, 50).unwrap().total, 0);
        // Once the zone locks the folder is as good as gone.
        library.close_zone(ZoneKind::Private);
        assert!(matches!(library.list_items(&query(&folder), 0, 50), Err(Error::NotFound)));
        assert!(matches!(library.list_items(&query(root), 0, 50), Err(Error::NotFound)));
    }

    #[test]
    fn the_root_lists_public_and_open_zones_together_and_only_those() {
        use crate::model::{ItemQuery, SortKey};
        let (_dir, library) = setup();
        let source = tempfile::tempdir().unwrap();
        let (a, b) = (source.path().join("b-private.png"), source.path().join("a-public.png"));
        fs::write(&a, png()).unwrap();
        fs::write(&b, png()).unwrap();
        library.import(crate::PUBLIC_ROOT, &[&b], ImportMode::Copy).unwrap();
        let sealer = FakeSealer(Mutex::new(0));
        library.import_to_zone(ZoneKind::Private, root_of(ZoneKind::Private), &[&a], ImportMode::Copy, &sealer).unwrap();
        let query =
            |sort| ItemQuery { folder_id: "root".into(), text: String::new(), tags: vec![], any_tags: vec![], hidden_kinds: vec![], sort, seed: 0, deep: true };
        let names = |page: crate::ItemPage| page.items.iter().map(|i| (i.name.clone(), i.zone)).collect::<Vec<_>>();

        // Zone not asked for: Public only, even though the zone is open in the library.
        assert_eq!(names(library.list_items_across(&query(SortKey::Name), &[], 0, 50).unwrap()), [("a-public.png".into(), ZoneKind::Public)]);
        let open = [ZoneKind::Private];
        let page = library.list_items_across(&query(SortKey::Name), &open, 0, 50).unwrap();
        assert_eq!(page.total, 2);
        assert_eq!(names(page), [("a-public.png".into(), ZoneKind::Public), ("b-private.png".into(), ZoneKind::Private)]);
        // Paging cuts the merged order, not each source.
        let second = library.list_items_across(&query(SortKey::Name), &open, 1, 1).unwrap();
        assert_eq!((second.total, names(second)), (2, vec![("b-private.png".into(), ZoneKind::Private)]));
        // Search works across both.
        let mut search = query(SortKey::Name);
        search.text = "private".into();
        assert_eq!(library.list_items_across(&search, &open, 0, 50).unwrap().total, 1);
        // Ids and shapes follow the same order and size.
        assert_eq!(library.list_item_ids_across(&query(SortKey::Newest), &open).unwrap().len(), 2);
        assert_eq!(library.list_shapes_across(&query(SortKey::Newest), &open).unwrap().len(), 2);
        let manual = library.list_items_across(&query(SortKey::Manual), &open, 0, 50).unwrap();
        assert_eq!(manual.items.iter().map(|i| i.zone).collect::<Vec<_>>(), [ZoneKind::Public, ZoneKind::Private]);
        // Once the zone closes it contributes nothing, and nothing fails.
        library.close_zone(ZoneKind::Private);
        assert_eq!(library.list_items_across(&query(SortKey::Name), &open, 0, 50).unwrap().total, 1);
    }

    #[test]
    fn a_locked_zone_takes_nothing() {
        let (_dir, library) = setup();
        library.close_zone(ZoneKind::Private);
        let sealer = FakeSealer(Mutex::new(0));
        let none: [&Path; 0] = [];
        assert!(matches!(library.import_to_zone(ZoneKind::Private, root_of(ZoneKind::Private), &none, ImportMode::Copy, &sealer), Err(Error::Locked)));
        assert!(matches!(library.create_zone_folder(ZoneKind::Private, root_of(ZoneKind::Private), "x"), Err(Error::Locked)));
    }
}
