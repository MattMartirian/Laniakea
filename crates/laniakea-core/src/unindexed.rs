//! Keeping the protected zones out of the search index of Windows (GDD 5.5). There is nothing to read in them, so all it
//! could get is their random names and sizes, by opening files that are in use.

#[cfg(windows)]
pub(crate) use windows::mark;

/// Only Windows has the mark.
#[cfg(not(windows))]
pub(crate) fn mark(_dir: &std::path::Path) {}

#[cfg(windows)]
mod windows {
    #![allow(unsafe_code)]
    use std::fs;
    use std::os::windows::fs::MetadataExt;
    use std::path::Path;

    use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_NOT_CONTENT_INDEXED, SetFileAttributesW};

    use crate::watch::wide;

    /// Tells Windows not to read a folder. What is made in it from then on inherits that. A drive that cannot note it is
    /// left as it is: the content is encrypted anyway.
    pub(crate) fn mark(dir: &Path) {
        let Ok(attributes) = fs::symlink_metadata(dir).map(|meta| meta.file_attributes()) else { return };
        if attributes & FILE_ATTRIBUTE_NOT_CONTENT_INDEXED != 0 {
            return;
        }
        // One made by an earlier version has folders already. They go first, so one that was cut here starts again.
        for inner in fs::read_dir(dir).into_iter().flatten().flatten() {
            if inner.file_type().is_ok_and(|kind| kind.is_dir()) {
                mark(&inner.path());
            }
        }
        if let Ok(path) = wide(dir) {
            // SAFETY: the path ends in a zero and lives until the call returns.
            unsafe { SetFileAttributesW(path.as_ptr(), attributes | FILE_ATTRIBUTE_NOT_CONTENT_INDEXED) };
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::{Layout, ZoneKind, zones::ZoneRegistry};

        fn is_marked(path: &Path) -> bool {
            fs::metadata(path).unwrap().file_attributes() & FILE_ATTRIBUTE_NOT_CONTENT_INDEXED != 0
        }

        #[test]
        fn the_zones_are_left_out_of_the_search_index_and_public_is_not() {
            let tmp = tempfile::tempdir().unwrap();
            let layout = Layout::new(tmp.path());
            layout.prepare().unwrap();
            let zone = ZoneRegistry::load(&layout).unwrap().add(&layout, ZoneKind::Private).unwrap().dir.clone();
            let inside = layout.zone_dir(&zone).join("data");
            fs::create_dir(&inside).unwrap();
            fs::write(inside.join("sealed"), "x").unwrap();
            assert!(is_marked(&layout.zone_dir(&zone)) && is_marked(&inside.join("sealed")), "from the start");
            assert!(!is_marked(&layout.public_dir()));
        }

        #[test]
        fn a_zone_of_an_earlier_version_is_marked_with_the_folders_it_has() {
            let tmp = tempfile::tempdir().unwrap();
            let inner = tmp.path().join("zone/data/0a");
            fs::create_dir_all(&inner).unwrap();
            mark(&tmp.path().join("zone"));
            fs::write(inner.join("sealed"), "x").unwrap();
            assert!(is_marked(&inner) && is_marked(&inner.join("sealed")));
        }
    }
}
