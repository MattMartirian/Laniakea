//! A backup file (docs/backup.md): a password slot, then one encrypted stream.
//!
//! ```text
//! "LNKB" | version u16 | backup_id [16] | m_kib u32 | t u32 | p u32 | salt [16] | wrapped key [72] | container
//! ```
//!
//! Every backup has its own random key, used for that one stream and wrapped by the password through Argon2id. The
//! stream is the file container, with its own kind and subkey label, so its blocks open nowhere else. What the stream
//! says is not this crate's business.

use std::io::{self, Read, Seek, SeekFrom, Write};

use crate::container::{DecryptReader, EncryptWriter, Params, StreamKind};
use crate::keys::{self, ID_LEN, Id, SecretKey, WRAPPED_LEN, WrapPurpose, WrappedKey};
use crate::password::{self, KdfParams, SALT_LEN};
use crate::{Error, FORMAT_VERSION, Result};

pub const MAGIC: [u8; 4] = *b"LNKB";
/// Bytes before the stream.
pub const HEADER_LEN: usize = 4 + 2 + ID_LEN + 12 + SALT_LEN + WRAPPED_LEN;

/// Blocks encrypted or opened at a time, on several threads: 4 MiB of them, whatever the size of the backup.
const BATCH: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupHeader {
    pub backup_id: Id,
    params: KdfParams,
    salt: [u8; SALT_LEN],
    wrapped: WrappedKey,
}

fn context(id: &Id, params: &KdfParams, salt: &[u8; SALT_LEN]) -> Vec<u8> {
    let mut c = Vec::with_capacity(ID_LEN + 12 + SALT_LEN);
    c.extend_from_slice(id);
    for n in [params.m_kib, params.t, params.p] {
        c.extend_from_slice(&n.to_le_bytes());
    }
    c.extend_from_slice(salt);
    c
}

impl BackupHeader {
    /// Makes the key of a new backup and wraps it under `password`.
    pub fn create(password: &[u8], params: KdfParams) -> Result<(Self, SecretKey)> {
        params.validate(true)?;
        let (backup_id, salt, key) = (keys::new_id(), password::new_salt(), SecretKey::generate());
        let kek = password::derive_key(password, &salt, &params)?;
        let wrapped = keys::wrap(&kek, WrapPurpose::BackupSlot, &context(&backup_id, &params, &salt), &key);
        Ok((Self { backup_id, params, salt, wrapped }, key))
    }

    /// Opens the backup's key. A wrong password and a damaged header give the same error.
    pub fn unlock(&self, password: &[u8]) -> Result<SecretKey> {
        let kek = password::derive_key(password, &self.salt, &self.params)?;
        keys::unwrap(&kek, WrapPurpose::BackupSlot, &context(&self.backup_id, &self.params, &self.salt), &self.wrapped)
    }

    pub fn encode(&self) -> [u8; HEADER_LEN] {
        let mut out = Vec::with_capacity(HEADER_LEN);
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        out.extend_from_slice(&context(&self.backup_id, &self.params, &self.salt));
        out.extend_from_slice(&self.wrapped.0);
        out.try_into().expect("the parts add up to the length")
    }

    /// Parses a header. Rejects KDF parameters above the maximum before any work is done.
    pub fn decode(data: &[u8; HEADER_LEN]) -> Result<Self> {
        if data[..4] != MAGIC {
            return Err(Error::Format("not a Laniakea backup"));
        }
        let version = u16::from_le_bytes([data[4], data[5]]);
        if version > FORMAT_VERSION {
            return Err(Error::UnsupportedVersion(version));
        }
        if version != FORMAT_VERSION {
            return Err(Error::Format("unknown backup version"));
        }
        let mut rest = &data[6..];
        let backup_id: Id = array(&mut rest);
        let [m_kib, t, p] = [(); 3].map(|()| u32::from_le_bytes(array(&mut rest)));
        let params = KdfParams { m_kib, t, p };
        params.validate(false)?;
        Ok(Self { backup_id, params, salt: array(&mut rest), wrapped: WrappedKey(array(&mut rest)) })
    }
}

fn array<const N: usize>(rest: &mut &[u8]) -> [u8; N] {
    let (head, tail) = rest.split_at(N);
    *rest = tail;
    head.try_into().expect("split at this length")
}

/// Starts a backup: writes the header and returns the writer of its content. Call `finish` on it at the end, or the
/// backup will not open.
pub fn write<W: Write>(mut out: W, header: &BackupHeader, key: &SecretKey) -> Result<EncryptWriter<W>> {
    out.write_all(&header.encode())?;
    Ok(EncryptWriter::new(out, key, header.backup_id, StreamKind::Backup, Params::DEFAULT)?.with_batch(BATCH))
}

/// Reads the header at the start of a file.
pub fn read_header(input: &mut (impl Read + Seek)) -> Result<BackupHeader> {
    let mut bytes = [0u8; HEADER_LEN];
    input.seek(SeekFrom::Start(0))?;
    input.read_exact(&mut bytes).map_err(|_| Error::Format("shorter than a backup header"))?;
    BackupHeader::decode(&bytes)
}

/// Opens the content of a backup. Each block is authenticated as it is read, and the end only reads as the end when the
/// real last block is there, so a cut backup gives an error and never a short content.
pub fn read<R: Read + Seek>(input: R, header: &BackupHeader, key: &SecretKey) -> Result<DecryptReader<AfterHeader<R>>> {
    Ok(DecryptReader::new(AfterHeader(input), key, &header.backup_id, StreamKind::Backup)?.with_batch(BATCH))
}

/// The file as if it began right after the backup's header.
pub struct AfterHeader<R>(R);

impl<R: Read> Read for AfterHeader<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        self.0.read(out)
    }
}

impl<R: Seek> Seek for AfterHeader<R> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        const SKIP: u64 = HEADER_LEN as u64;
        let to = match to {
            SeekFrom::Start(at) => SeekFrom::Start(at.checked_add(SKIP).ok_or(io::ErrorKind::InvalidInput)?),
            other => other,
        };
        self.0.seek(to)?.checked_sub(SKIP).ok_or_else(|| io::ErrorKind::InvalidInput.into())
    }
}
