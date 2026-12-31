//! Reading and writing the sealed files of a protected zone a piece at a time, so a file of any size takes the same
//! memory, and one that is played is only opened around where it is playing.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

use laniakea_crypto::container::{HEADER_LEN, Header, SealedPart, Shape};
use zeroize::Zeroizing;

use crate::error::{Error, Result};
use crate::library::Library;
use crate::model::ZoneKind;
use crate::sealer::Sealer;
use crate::watch::Check;

/// Blocks opened at a time: 1 MiB with the usual size of a block.
const READ_BLOCKS: u64 = 16;
/// How much plaintext is copied at a time.
const PIECE: usize = 1024 * 1024;

/// The plaintext of a sealed file. What it gives has been authenticated, and a file that was cut short fails instead of
/// ending early. Once the zone is locked every read fails, but for what had been opened already.
pub struct SealedReader<S: Sealer> {
    file: File,
    sealer: S,
    zone: ZoneKind,
    id: String,
    wrapped: Vec<u8>,
    header: [u8; HEADER_LEN],
    container_len: u64,
    shape: Shape,
    pos: u64,
    /// The blocks that are open.
    open: std::ops::Range<u64>,
    plain: Zeroizing<Vec<u8>>,
}

impl<S: Sealer> SealedReader<S> {
    pub(crate) fn new(path: &Path, zone: ZoneKind, id: &str, wrapped: Vec<u8>, sealer: S) -> Result<Self> {
        let mut file = File::open(path)?;
        let container_len = file.metadata()?.len();
        let mut header = [0; HEADER_LEN];
        file.read_exact(&mut header)?;
        let shape = Header::decode(&header).and_then(|h| Shape::new(h.params, container_len)).map_err(|_| Error::VerifyFailed)?;
        Ok(SealedReader { file, sealer, zone, id: id.to_owned(), wrapped, header, container_len, shape, pos: 0, open: 0..0, plain: Default::default() })
    }

    /// Length of the plaintext.
    pub fn len(&self) -> u64 {
        self.shape.plaintext_len
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Opens the blocks from `first` on.
    fn load(&mut self, first: u64) -> Result<()> {
        self.open = 0..0;
        let blocks = first..(first + READ_BLOCKS).min(self.shape.blocks);
        let place = self.shape.sealed(blocks.clone());
        let mut sealed = vec![0; (place.end - place.start) as usize];
        self.file.seek(SeekFrom::Start(place.start))?;
        self.file.read_exact(&mut sealed)?;
        let part = SealedPart { header: &self.header, container_len: self.container_len, first, blocks: &sealed };
        self.plain = Zeroizing::new(self.sealer.open_blocks(self.zone, &self.id, &self.wrapped, part)?);
        self.open = blocks;
        Ok(())
    }

    /// All of it, when it is no longer than `max`.
    pub(crate) fn read_all(mut self, max: u64) -> Result<Zeroizing<Vec<u8>>> {
        if self.len() > max {
            return Err(Error::Unsupported);
        }
        // With its whole size at once: a buffer that grows leaves copies of itself behind.
        let mut plain = Zeroizing::new(Vec::with_capacity(self.len() as usize + 1));
        self.read_to_end(&mut plain)?;
        Ok(plain)
    }
}

impl<S: Sealer> Read for SealedReader<S> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        let ended = self.pos >= self.len();
        // At the end the last block is opened too: only it can tell that this is the end.
        let block = if ended { self.shape.blocks - 1 } else { self.shape.block_of(self.pos) };
        if !self.open.contains(&block) {
            self.load(block).map_err(io::Error::other)?;
        }
        if ended {
            return Ok(0);
        }
        let from = &self.plain[(self.pos - self.shape.start(self.open.start)) as usize..];
        let n = from.len().min(out.len());
        out[..n].copy_from_slice(&from[..n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl<S: Sealer> Seek for SealedReader<S> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let new = match to {
            SeekFrom::Start(p) => Some(p),
            SeekFrom::End(d) => self.len().checked_add_signed(d),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
        };
        self.pos = new.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.pos)
    }
}

/// Hands `from` over piece by piece, asking before each one is handed over. Returns the hash of all of it.
pub(crate) fn pump(from: &mut dyn Read, check: Check, mut to: impl FnMut(&[u8]) -> Result<()>) -> Result<String> {
    let mut hasher = blake3::Hasher::new();
    let mut piece = Zeroizing::new(vec![0; PIECE]);
    loop {
        let n = match from.read(&mut piece) {
            Ok(0) => return Ok(hasher.finalize().to_hex().to_string()),
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            done => done?,
        };
        check(n as u64)?;
        hasher.update(&piece[..n]);
        to(&piece[..n])?;
    }
}

/// Writes a file through a partial one, and returns once its bytes are on the disk and not only in a cache: the
/// original is destroyed after this.
pub(crate) fn write_durably<T>(dest: &Path, write: impl FnOnce(&mut File) -> Result<T>) -> Result<T> {
    let partial = dest.with_extension("part");
    let written = File::create(&partial).map_err(Error::from).and_then(|mut file| {
        let done = write(&mut file)?;
        file.sync_all()?;
        Ok(done)
    });
    let placed = written.and_then(|done| fs::rename(&partial, dest).map(|()| done).map_err(Error::from));
    placed.inspect_err(|_| {
        let _ = fs::remove_file(&partial);
    })
}

impl Library {
    /// Reads an item of an open protected zone.
    pub(crate) fn open_sealed<S: Sealer>(&self, zone: ZoneKind, id: &str, sealer: S) -> Result<SealedReader<S>> {
        if !crate::ids::is_valid_id(id) {
            return Err(Error::NotFound);
        }
        let wrapped = Self::not_there(self.with_zone(zone, |c| Self::item_wrapped_key(c, id)))?;
        SealedReader::new(&self.layout.zone_data(&self.zone_dir_name(zone)?, id), zone, id, wrapped, sealer)
    }

    /// Reads an item of any zone.
    pub(crate) fn open_item<'a>(&self, zone: ZoneKind, id: &str, sealer: &'a dyn Sealer) -> Result<Box<dyn Read + 'a>> {
        if zone == ZoneKind::Public {
            let path = self.with_index(zone, |conn| self.item_path(conn, id))?;
            return Ok(Box::new(File::open(path)?));
        }
        Ok(Box::new(self.open_sealed(zone, id, sealer)?))
    }

    /// Seals what `from` gives as the content of `item`, reads it back and compares. Returns the wrapped key and the hash.
    /// Whatever fails, nothing is left of it.
    pub(crate) fn seal_verified(&self, zone: ZoneKind, item: &str, from: &mut dyn Read, sealer: &dyn Sealer, check: Check) -> Result<(Vec<u8>, String)> {
        let wrapped = sealer.new_file_key(zone, item)?;
        let dest = self.layout.zone_data(&self.zone_dir_name(zone)?, item);
        fs::create_dir_all(dest.parent().ok_or(Error::Database)?)?;
        let hash = write_durably(&dest, |file| {
            let mut sealing = sealer.begin_seal(zone, item, &wrapped)?;
            let hash = pump(from, check, |piece| Ok(file.write_all(&sealing.write(piece)?)?))?;
            file.write_all(&sealing.finish()?)?;
            Ok(hash)
        })?;
        let back = SealedReader::new(&dest, zone, item, wrapped.clone(), sealer).and_then(|mut copy| pump(&mut copy, check, |_| Ok(())));
        let outcome = match back {
            Ok(back) if back == hash => return Ok((wrapped, hash)),
            Err(err @ (Error::Locked | Error::WorkerUnavailable | Error::Cancelled)) => err,
            _ => Error::VerifyFailed,
        };
        let _ = fs::remove_file(&dest);
        Err(outcome)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::sealer::testing::FakeSealer;

    const ID: &str = "000102030405060708090a0b0c0d0e0f";

    fn sealed(dir: &Path, plain: &[u8]) -> (std::path::PathBuf, FakeSealer) {
        let sealer = FakeSealer(Mutex::new(6));
        let mut sealing = sealer.begin_seal(ZoneKind::Private, ID, &[7]).unwrap();
        let mut container = sealing.write(plain).unwrap();
        container.extend(sealing.finish().unwrap());
        let path = dir.join("sealed");
        fs::write(&path, container).unwrap();
        (path, sealer)
    }

    #[test]
    fn a_sealed_file_reads_like_the_original_from_any_place() {
        let dir = tempfile::tempdir().unwrap();
        for len in [0usize, 5, 65_536, 3_000_000] {
            let plain: Vec<u8> = (0..len).map(|n| (n % 253) as u8).collect();
            let (path, sealer) = sealed(dir.path(), &plain);
            let mut reader = SealedReader::new(&path, ZoneKind::Private, ID, vec![7], &sealer).unwrap();
            assert_eq!(reader.len(), len as u64);
            for at in [len * 2 / 3, 0, len, len / 2] {
                reader.seek(SeekFrom::Start(at as u64)).unwrap();
                let mut rest = Vec::new();
                reader.read_to_end(&mut rest).unwrap();
                assert!(rest == plain[at..], "{len} from {at}");
            }
        }
    }

    #[test]
    fn one_cut_short_or_changed_fails_and_never_ends_early() {
        let dir = tempfile::tempdir().unwrap();
        let (path, sealer) = sealed(dir.path(), &vec![1; 3_000_000]);
        let whole = fs::read(&path).unwrap();
        let mut changed = whole.clone();
        changed[2_500_000] ^= 1;
        for bytes in [&whole[..48 + 20 * (65_536 + 16)], &whole[..whole.len() - 1], &changed] {
            fs::write(&path, bytes).unwrap();
            let mut reader = SealedReader::new(&path, ZoneKind::Private, ID, vec![7], &sealer).unwrap();
            assert!(matches!(pump(&mut reader, &|_| Ok(()), |_| Ok(())), Err(Error::VerifyFailed)));
        }
    }
}
