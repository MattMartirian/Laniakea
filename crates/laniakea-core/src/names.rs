//! Folder and file names that are safe to create on disk. Public folders are
//! real directories, so a name must never escape its parent or clash with
//! what Windows reserves.

use crate::error::{Error, Result};

const MAX_LEN: usize = 200;

const RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM0", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT0", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5",
    "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Trims the name and checks it can be one path component on every OS we
/// target. Returns the trimmed name.
pub fn check_name(name: &str) -> Result<String> {
    let name = name.trim();
    let bad_char = |c: char| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*');
    if name.is_empty() || name.chars().count() > MAX_LEN || name.chars().any(bad_char) || name.ends_with('.') || is_partial(name) {
        return Err(Error::InvalidName);
    }
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    if RESERVED.iter().any(|r| r.eq_ignore_ascii_case(stem)) {
        return Err(Error::InvalidName);
    }
    Ok(name.to_owned())
}

/// Our own half-written copies are named `.<file name>.part` until they are whole.
pub(crate) fn is_partial(name: &str) -> bool {
    name.starts_with('.') && name.to_ascii_lowercase().ends_with(".part")
}

/// Files the system leaves in folders to draw them, and the lock files of Office. They are not the user's.
pub(crate) fn is_system_file(name: &str) -> bool {
    ["desktop.ini", "thumbs.db", ".ds_store"].iter().any(|s| s.eq_ignore_ascii_case(name)) || name.starts_with("~$")
}

/// `stem (n).ext` for the n-th attempt at a free file name.
pub(crate) fn numbered(file_name: &str, n: u32) -> String {
    match file_name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem} ({n}).{ext}"),
        _ => format!("{file_name} ({n})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_ordinary_names() {
        assert_eq!(check_name("  Trips 2026 ").unwrap(), "Trips 2026");
        assert_eq!(check_name("photo.jpg").unwrap(), "photo.jpg");
        assert_eq!(check_name(".gitignore").unwrap(), ".gitignore");
    }

    #[test]
    fn rejects_unsafe_names() {
        for bad in ["", "  ", "..", ".", "a/b", "a\\b", "c:", "con", "Com1.txt", "x.", ".photo.jpg.part", "a\u{0}b"] {
            assert!(check_name(bad).is_err(), "{bad:?} should be rejected");
        }
        assert!(check_name(&"a".repeat(201)).is_err());
    }

    #[test]
    fn numbers_names() {
        assert_eq!(numbered("a.jpg", 2), "a (2).jpg");
        assert_eq!(numbered("archive.tar.gz", 3), "archive.tar (3).gz");
        assert_eq!(numbered("README", 2), "README (2)");
    }
}
