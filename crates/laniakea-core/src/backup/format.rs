//! What a backup says, as a plain stream of records (docs/backup.md). Encrypting it is the caller's work.
//!
//! ```text
//! H  length u32, JSON      what was picked, when, and how much there is; always the first
//! S  name, length u32, bytes             a settings file
//! D  path                                a folder
//! F  path, modified i64 (ms), blocks (length u32, bytes)..., 0 u32, complete u8, BLAKE3 [32]
//! E  files u64, bytes u64                the end
//! ```
//!
//! A name or path is a length (u32) and UTF-8 text with `/` between its parts. Files come in blocks, so one of any size
//! needs no more memory than a block, and one that cannot be read to its end is marked as such instead of ruining the rest.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// Version of these records. A newer one is refused (INV-D3).
pub(super) const VERSION: u32 = 1;
const BLOCK: usize = 256 * 1024;
/// Longest path in bytes, and longest header or settings file. More than any real one, little enough to hold in memory.
const MAX_PATH: u32 = 128 * 1024;
const MAX_SMALL: u32 = 16 * 1024 * 1024;

/// What to keep of one zone. Files need the structure they belong to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneParts {
    pub structure: bool,
    pub files: bool,
}

/// What a backup holds. The default is nothing; [`BackupParts::ALL`] is the 1:1 copy.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupParts {
    pub settings: bool,
    pub public: ZoneParts,
    pub private: ZoneParts,
    pub hidden: ZoneParts,
}

impl BackupParts {
    const WHOLE: ZoneParts = ZoneParts { structure: true, files: true };
    pub const ALL: BackupParts = BackupParts { settings: true, public: Self::WHOLE, private: Self::WHOLE, hidden: Self::WHOLE };

    /// The same choice with the structure of every zone whose files were picked.
    pub fn normalized(mut self) -> Self {
        for zone in [&mut self.public, &mut self.private, &mut self.hidden] {
            zone.structure |= zone.files;
        }
        self
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether any part of the library itself is in it, and not only the settings.
    pub fn has_library(&self) -> bool {
        self.public.structure || self.private.structure || self.hidden.structure
    }
}

/// The first record of a backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupInfo {
    pub(super) version: u32,
    pub parts: BackupParts,
    /// When it was made, in milliseconds since 1970.
    pub created: i64,
    /// About how many files and bytes it holds, counted before writing it: for progress and free space.
    pub files: u64,
    pub bytes: u64,
}

pub(super) struct Writer<'a>(pub &'a mut dyn Write);

impl Writer<'_> {
    fn sized(&mut self, bytes: &[u8]) -> Result<()> {
        let len = u32::try_from(bytes.len()).map_err(|_| Error::InvalidRequest)?;
        self.0.write_all(&len.to_le_bytes())?;
        Ok(self.0.write_all(bytes)?)
    }

    pub fn info(&mut self, info: &BackupInfo) -> Result<()> {
        self.0.write_all(b"H")?;
        self.sized(&serde_json::to_vec(info).expect("plain struct"))
    }

    pub fn setting(&mut self, name: &str, bytes: &[u8]) -> Result<()> {
        self.0.write_all(b"S")?;
        self.sized(name.as_bytes())?;
        self.sized(bytes)
    }

    pub fn folder(&mut self, path: &str) -> Result<()> {
        self.0.write_all(b"D")?;
        self.sized(path.as_bytes())
    }

    /// Writes a file from `source`, telling `watch` of every block. True when it was read to the end. An error is one of
    /// the backup's own file, or of `watch`; a source that fails only makes the answer false.
    pub fn file(&mut self, path: &str, modified: i64, source: &mut dyn Read, watch: &mut dyn FnMut(u64) -> Result<()>) -> Result<bool> {
        self.0.write_all(b"F")?;
        self.sized(path.as_bytes())?;
        self.0.write_all(&modified.to_le_bytes())?;
        let mut hash = blake3::Hasher::new();
        let mut block = vec![0u8; BLOCK];
        let complete = loop {
            let n = match source.read(&mut block) {
                Ok(0) => break true,
                Ok(n) => n,
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break false,
            };
            hash.update(&block[..n]);
            self.sized(&block[..n])?;
            watch(n as u64)?;
        };
        self.0.write_all(&0u32.to_le_bytes())?;
        self.0.write_all(&[u8::from(complete)])?;
        self.0.write_all(hash.finalize().as_bytes())?;
        Ok(complete)
    }

    pub fn end(&mut self, files: u64, bytes: u64) -> Result<()> {
        self.0.write_all(b"E")?;
        self.0.write_all(&files.to_le_bytes())?;
        Ok(self.0.write_all(&bytes.to_le_bytes())?)
    }
}

/// Where a reader puts what it finds.
pub(super) trait Sink {
    fn setting(&mut self, name: String, bytes: Vec<u8>) -> Result<()>;
    fn folder(&mut self, path: &Path) -> Result<()>;
    /// A file begins; the blocks go to the writer it returns.
    fn begin(&mut self, path: &Path) -> Result<Box<dyn Write>>;
    /// The file just written is whole and its hash is `hash`.
    fn done(&mut self, path: &Path, modified: i64, hash: &blake3::Hash) -> Result<()>;
}

fn array<const N: usize>(input: &mut dyn Read) -> Result<[u8; N]> {
    let mut bytes = [0u8; N];
    input.read_exact(&mut bytes).map_err(damaged)?;
    Ok(bytes)
}

/// A backup that stops short or does not authenticate is damaged. Anything else the disk says stays as it is.
fn damaged(err: io::Error) -> Error {
    match err.kind() {
        io::ErrorKind::UnexpectedEof | io::ErrorKind::InvalidData => Error::VerifyFailed,
        _ => err.into(),
    }
}

fn sized(input: &mut dyn Read, max: u32) -> Result<Vec<u8>> {
    let len = u32::from_le_bytes(array(input)?);
    if len > max {
        return Err(Error::VerifyFailed);
    }
    let mut bytes = vec![0u8; len as usize];
    input.read_exact(&mut bytes).map_err(damaged)?;
    Ok(bytes)
}

fn text(input: &mut dyn Read) -> Result<String> {
    String::from_utf8(sized(input, MAX_PATH)?).map_err(|_| Error::VerifyFailed)
}

/// A path as this system writes it, once it is certain that it stays inside the library: no root, no drive, no `..`, and
/// nothing Windows would read as something else than a name.
fn inside(path: &str) -> Result<PathBuf> {
    let plain = |part: &str| !part.is_empty() && part != "." && part != ".." && !part.contains(['\\', ':', '\0']);
    if !path.split('/').all(plain) {
        return Err(Error::VerifyFailed);
    }
    Ok(path.split('/').collect())
}

/// Reads the first record.
pub(super) fn read_info(input: &mut dyn Read) -> Result<BackupInfo> {
    if array(input)? != *b"H" {
        return Err(Error::VerifyFailed);
    }
    let json = sized(input, MAX_SMALL)?;
    // The version first and alone: the rest of a newer header may not make sense here.
    let value: serde_json::Value = serde_json::from_slice(&json).map_err(|_| Error::VerifyFailed)?;
    if value["version"].as_u64().is_none_or(|v| v > u64::from(VERSION)) {
        return Err(Error::FormatTooNew);
    }
    serde_json::from_value(value).map_err(|_| Error::VerifyFailed)
}

/// Reads everything after the first record into `sink`, checking every hash and that nothing is missing at the end.
pub(super) fn read_rest(input: &mut dyn Read, sink: &mut dyn Sink, watch: &mut dyn FnMut(u64) -> Result<()>) -> Result<()> {
    let (mut files, mut bytes) = (0u64, 0u64);
    let mut block = vec![0u8; BLOCK];
    loop {
        match &array(input)? {
            b"S" => {
                let name = text(input)?;
                sink.setting(name, sized(input, MAX_SMALL)?)?;
            }
            b"D" => sink.folder(&inside(&text(input)?)?)?,
            b"F" => {
                let path = inside(&text(input)?)?;
                let modified = i64::from_le_bytes(array(input)?);
                let mut out = sink.begin(&path)?;
                let mut hash = blake3::Hasher::new();
                loop {
                    let len = u32::from_le_bytes(array(input)?) as usize;
                    if len == 0 {
                        break;
                    }
                    let part = block.get_mut(..len).ok_or(Error::VerifyFailed)?;
                    input.read_exact(part).map_err(damaged)?;
                    hash.update(part);
                    out.write_all(part)?;
                    bytes += len as u64;
                    watch(len as u64)?;
                }
                out.flush()?;
                drop(out);
                let [complete] = array(input)?;
                let hash = hash.finalize();
                // A finished backup holds no incomplete file.
                if complete != 1 || hash != blake3::Hash::from_bytes(array(input)?) {
                    return Err(Error::VerifyFailed);
                }
                sink.done(&path, modified, &hash)?;
                files += 1;
            }
            b"E" => {
                let counted = (u64::from_le_bytes(array(input)?), u64::from_le_bytes(array(input)?));
                // Asking for more is also what makes the encrypted stream prove that it really ends here.
                let more = input.read(&mut [0u8; 1]).map_err(damaged)?;
                return if counted == (files, bytes) && more == 0 { Ok(()) } else { Err(Error::VerifyFailed) };
            }
            _ => return Err(Error::VerifyFailed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_that_could_leave_the_library_is_refused() {
        for bad in ["", "/etc", "../x", "a/../b", "a//b", "a/", "C:/x", "a\\b", "Public/x:stream", "."] {
            assert!(inside(bad).is_err(), "{bad}");
        }
        assert_eq!(inside("Public/Trips/a.png").unwrap(), Path::new("Public").join("Trips").join("a.png"));
    }

    /// Gives some bytes and then fails, like a disk with a bad sector.
    struct Failing(usize);

    impl Read for Failing {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            if self.0 == 0 {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            let n = self.0.min(out.len());
            self.0 -= n;
            Ok(n)
        }
    }

    #[test]
    fn a_file_read_only_halfway_is_marked_and_such_a_backup_does_not_open() {
        struct Nowhere;
        impl Sink for Nowhere {
            fn setting(&mut self, _: String, _: Vec<u8>) -> Result<()> {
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
        for (source, whole) in [(&mut Failing(300_000) as &mut dyn Read, false), (&mut Failing(300_000).take(300_000), true)] {
            let mut bytes = Vec::new();
            let mut writer = Writer(&mut bytes);
            assert_eq!(writer.file("Public/a", 0, source, &mut |_| Ok(())).unwrap(), whole);
            writer.end(1, 300_000).unwrap();
            assert_eq!(read_rest(&mut bytes.as_slice(), &mut Nowhere, &mut |_| Ok(())).is_ok(), whole);
        }
    }

    #[test]
    fn files_bring_their_structure_with_them() {
        let picked = BackupParts { hidden: ZoneParts { structure: false, files: true }, ..Default::default() }.normalized();
        assert!(picked.hidden.structure && !picked.public.structure);
        assert!(BackupParts::default().is_empty() && !BackupParts::ALL.is_empty());
    }
}
