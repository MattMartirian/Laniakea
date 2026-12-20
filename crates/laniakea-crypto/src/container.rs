//! Block-encrypted file container (Q-01, OD-03).
//!
//! The construction is STREAM (Hoang, Reyhanitabar, Rogaway, Vizár, 2015) as
//! implemented by RustCrypto's `aead-stream` crate (`StreamBE32`): every block
//! is sealed on its own with an AEAD whose nonce is
//! `nonce_prefix || block_index (u32, big endian) || last_block_flag (u8)`.
//!
//! Layout:
//!
//! ```text
//! header (48 bytes) | block 0 | block 1 | ... | block n-1 (last)
//! each block = ciphertext (block_size bytes, the last one 0..=block_size) + 16-byte tag
//! ```
//!
//! What this gives:
//! - **Header authenticated:** the 48 header bytes are the associated data of
//!   every block, so changing any header byte fails every block.
//! - **Reordering detected:** the block index is in the nonce.
//! - **Truncation and extension detected:** only the final block is sealed
//!   with the last-block flag. Cutting the file at a block boundary makes a
//!   non-final block look final; appending data makes the real final block
//!   look non-final. Both fail authentication.
//! - **Random access:** block `i` starts at `48 + i * (block_size + 16)` and
//!   can be decrypted alone, so seeking in a 10 GB video decrypts one block.
//! - **Cross-file swaps detected:** each file has its own random key, and its
//!   content key is derived with the file id, which is also in the header.
//!
//! Rule for writers: never encrypt two different plaintexts under the same
//! file key. Editing a file creates a new file key and a new file id. The
//! random nonce prefix is a second line of defense, not a license to reuse.

use std::io::{self, Read, Seek, SeekFrom, Write};

use aead_stream::{NewStream, StreamBE32, StreamPrimitive};
use aes_gcm::Aes256Gcm;
use chacha20poly1305::{KeyInit, XChaCha20Poly1305};
use zeroize::Zeroizing;

use crate::keys::{Id, SecretKey, SubkeyPurpose};
use crate::{Error, FORMAT_VERSION, Result, random_bytes};

pub const MAGIC: [u8; 4] = *b"LNKF";
pub const HEADER_LEN: usize = 48;
pub const TAG_LEN: usize = 16;
/// Smallest allowed block: 16 KiB.
pub const MIN_BLOCK_LOG2: u8 = 14;
/// Largest allowed block: 4 MiB.
pub const MAX_BLOCK_LOG2: u8 = 22;
const PREFIX_FIELD_LEN: usize = 19;

/// AEAD used for the blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Algorithm {
    /// XChaCha20-Poly1305: 192-bit nonce, so a 19-byte random prefix.
    /// Constant time in software on every CPU. Recommended default.
    XChaCha20Poly1305 = 1,
    /// AES-256-GCM: 96-bit nonce, so only a 7-byte random prefix.
    /// Fast with AES-NI; slow and harder to make constant time without it.
    Aes256Gcm = 2,
}

impl Algorithm {
    fn from_u8(v: u8) -> Result<Self> {
        match v {
            1 => Ok(Algorithm::XChaCha20Poly1305),
            2 => Ok(Algorithm::Aes256Gcm),
            _ => Err(Error::Format("unknown container algorithm")),
        }
    }

    fn prefix_len(self) -> usize {
        match self {
            Algorithm::XChaCha20Poly1305 => 19,
            Algorithm::Aes256Gcm => 7,
        }
    }
}

/// Which stream of a file this container holds. Each kind has its own subkey.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum StreamKind {
    Content = 1,
    Thumbnail = 2,
}

impl StreamKind {
    fn from_u8(v: u8) -> Result<Self> {
        match v {
            1 => Ok(StreamKind::Content),
            2 => Ok(StreamKind::Thumbnail),
            _ => Err(Error::Format("unknown stream kind")),
        }
    }

    fn purpose(self) -> SubkeyPurpose {
        match self {
            StreamKind::Content => SubkeyPurpose::FileContent,
            StreamKind::Thumbnail => SubkeyPurpose::FileThumbnail,
        }
    }
}

/// Container parameters chosen when writing. Readers take them from the header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Params {
    pub algorithm: Algorithm,
    /// Block size as a power of two (16 = 64 KiB, 18 = 256 KiB, 20 = 1 MiB).
    pub block_log2: u8,
}

impl Params {
    /// Recommended defaults (see `docs/crypto-prototype-report.md`).
    pub const DEFAULT: Params = Params {
        algorithm: Algorithm::XChaCha20Poly1305,
        block_log2: 16,
    };

    pub fn block_size(&self) -> usize {
        1usize << self.block_log2
    }
}

impl Default for Params {
    fn default() -> Self {
        Params::DEFAULT
    }
}

/// Parsed container header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub params: Params,
    pub kind: StreamKind,
    pub file_id: Id,
    nonce_prefix: [u8; PREFIX_FIELD_LEN],
}

impl Header {
    fn new(params: Params, kind: StreamKind, file_id: Id) -> Self {
        let mut nonce_prefix = [0u8; PREFIX_FIELD_LEN];
        random_bytes(&mut nonce_prefix[..params.algorithm.prefix_len()]);
        Header {
            params,
            kind,
            file_id,
            nonce_prefix,
        }
    }

    pub fn encode(&self) -> [u8; HEADER_LEN] {
        let mut h = [0u8; HEADER_LEN];
        h[0..4].copy_from_slice(&MAGIC);
        h[4..6].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
        h[6] = self.params.algorithm as u8;
        h[7] = self.params.block_log2;
        h[8] = self.kind as u8;
        h[9..25].copy_from_slice(&self.file_id);
        h[25..44].copy_from_slice(&self.nonce_prefix);
        // h[44..48] reserved, must be zero.
        h
    }

    pub fn decode(h: &[u8; HEADER_LEN]) -> Result<Self> {
        if h[0..4] != MAGIC {
            return Err(Error::Format("not a Laniakea container"));
        }
        let version = u16::from_le_bytes([h[4], h[5]]);
        if version > FORMAT_VERSION {
            return Err(Error::UnsupportedVersion(version));
        }
        if version != FORMAT_VERSION {
            return Err(Error::Format("unknown container version"));
        }
        let algorithm = Algorithm::from_u8(h[6])?;
        let block_log2 = h[7];
        if !(MIN_BLOCK_LOG2..=MAX_BLOCK_LOG2).contains(&block_log2) {
            return Err(Error::Format("block size out of range"));
        }
        let kind = StreamKind::from_u8(h[8])?;
        let mut file_id = [0u8; 16];
        file_id.copy_from_slice(&h[9..25]);
        let mut nonce_prefix = [0u8; PREFIX_FIELD_LEN];
        nonce_prefix.copy_from_slice(&h[25..44]);
        if nonce_prefix[algorithm.prefix_len()..]
            .iter()
            .any(|&b| b != 0)
            || h[44..48].iter().any(|&b| b != 0)
        {
            return Err(Error::Format("non-zero reserved bytes"));
        }
        Ok(Header {
            params: Params {
                algorithm,
                block_log2,
            },
            kind,
            file_id,
            nonce_prefix,
        })
    }
}

enum Cipher {
    XChaCha(StreamBE32<XChaCha20Poly1305>),
    // Boxed: the expanded AES key schedule is much larger than ChaCha's key.
    Aes(Box<StreamBE32<Aes256Gcm>>),
}

impl Cipher {
    fn new(file_key: &SecretKey, header: &Header) -> Self {
        let alg = header.params.algorithm;
        let mut ctx = [0u8; 1 + 16];
        ctx[0] = alg as u8;
        ctx[1..].copy_from_slice(&header.file_id);
        let key = file_key.derive(header.kind.purpose(), &ctx);
        let prefix = &header.nonce_prefix[..alg.prefix_len()];
        match alg {
            Algorithm::XChaCha20Poly1305 => {
                let aead = XChaCha20Poly1305::new(key.expose().into());
                Cipher::XChaCha(StreamBE32::from_aead(
                    aead,
                    prefix.try_into().expect("19-byte prefix"),
                ))
            }
            Algorithm::Aes256Gcm => {
                let aead = Aes256Gcm::new(key.expose().into());
                Cipher::Aes(Box::new(StreamBE32::from_aead(
                    aead,
                    prefix.try_into().expect("7-byte prefix"),
                )))
            }
        }
    }

    fn seal(&self, index: u32, last: bool, aad: &[u8], buf: &mut Vec<u8>) {
        let r = match self {
            Cipher::XChaCha(s) => s.encrypt_in_place(index, last, aad, buf),
            Cipher::Aes(s) => s.encrypt_in_place(index, last, aad, buf),
        };
        r.expect("block encryption cannot fail for valid sizes");
    }

    fn open(&self, index: u32, last: bool, aad: &[u8], buf: &mut Vec<u8>) -> Result<()> {
        match self {
            Cipher::XChaCha(s) => s.decrypt_in_place(index, last, aad, buf),
            Cipher::Aes(s) => s.decrypt_in_place(index, last, aad, buf),
        }
        .map_err(|_| Error::Authentication)
    }
}

/// Streaming encryptor. Write plaintext, then call [`EncryptWriter::finish`].
/// Memory use is one block, whatever the file size.
pub struct EncryptWriter<W: Write> {
    inner: W,
    cipher: Cipher,
    header: [u8; HEADER_LEN],
    block_size: usize,
    buf: Zeroizing<Vec<u8>>,
    next_index: u64,
}

impl<W: Write> EncryptWriter<W> {
    /// Start a container. Writes the header immediately.
    pub fn new(
        mut inner: W,
        file_key: &SecretKey,
        file_id: Id,
        kind: StreamKind,
        params: Params,
    ) -> Result<Self> {
        if !(MIN_BLOCK_LOG2..=MAX_BLOCK_LOG2).contains(&params.block_log2) {
            return Err(Error::Format("block size out of range"));
        }
        let header = Header::new(params, kind, file_id);
        let cipher = Cipher::new(file_key, &header);
        let header = header.encode();
        inner.write_all(&header)?;
        let block_size = params.block_size();
        Ok(EncryptWriter {
            inner,
            cipher,
            header,
            block_size,
            buf: Zeroizing::new(Vec::with_capacity(block_size + TAG_LEN)),
            next_index: 0,
        })
    }

    fn seal_and_write(&mut self, last: bool) -> Result<()> {
        let index = u32::try_from(self.next_index).map_err(|_| Error::TooLarge)?;
        self.cipher.seal(index, last, &self.header, &mut self.buf);
        self.inner.write_all(&self.buf)?;
        self.buf.clear();
        self.next_index += 1;
        Ok(())
    }

    /// Seal the final block (possibly empty) and return the inner writer.
    pub fn finish(mut self) -> Result<W> {
        self.seal_and_write(true)?;
        self.inner.flush()?;
        Ok(self.inner)
    }
}

impl<W: Write> Write for EncryptWriter<W> {
    fn write(&mut self, mut data: &[u8]) -> io::Result<usize> {
        let total = data.len();
        while !data.is_empty() {
            // A full block is only sealed once we know more data follows,
            // because the final block must carry the last-block flag.
            if self.buf.len() == self.block_size {
                self.seal_and_write(false)?;
            }
            let take = (self.block_size - self.buf.len()).min(data.len());
            self.buf.extend_from_slice(&data[..take]);
            data = &data[take..];
        }
        Ok(total)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// Random-access decryptor. Implements [`Read`] and [`Seek`] over the
/// plaintext; each read decrypts only the blocks it touches, and the last
/// decrypted block is cached.
pub struct DecryptReader<R: Read + Seek> {
    inner: R,
    cipher: Cipher,
    header_bytes: [u8; HEADER_LEN],
    header: Header,
    block_size: u64,
    block_count: u64,
    plaintext_len: u64,
    pos: u64,
    cached_index: Option<u64>,
    cache: Zeroizing<Vec<u8>>,
}

impl<R: Read + Seek> DecryptReader<R> {
    /// Open a container. Only the header is read here; blocks are
    /// authenticated when they are read. `expected_file_id` and
    /// `expected_kind` come from the encrypted index, so a container swapped
    /// for another file's is rejected.
    pub fn new(
        mut inner: R,
        file_key: &SecretKey,
        expected_file_id: &Id,
        expected_kind: StreamKind,
    ) -> Result<Self> {
        let total_len = inner.seek(SeekFrom::End(0))?;
        inner.seek(SeekFrom::Start(0))?;
        let mut header_bytes = [0u8; HEADER_LEN];
        inner
            .read_exact(&mut header_bytes)
            .map_err(|_| Error::Format("container shorter than its header"))?;
        let header = Header::decode(&header_bytes)?;
        if &header.file_id != expected_file_id || header.kind != expected_kind {
            return Err(Error::Authentication);
        }
        let block_size = header.params.block_size() as u64;
        let sealed = block_size + TAG_LEN as u64;
        let body = total_len - HEADER_LEN as u64;
        // There is always at least one (final) block, even for empty files.
        if body < TAG_LEN as u64 {
            return Err(Error::Authentication);
        }
        let block_count = body.div_ceil(sealed);
        let last_sealed = body - (block_count - 1) * sealed;
        if last_sealed < TAG_LEN as u64 || block_count - 1 > u64::from(u32::MAX) {
            return Err(Error::Authentication);
        }
        let plaintext_len = body - block_count * TAG_LEN as u64;
        let cipher = Cipher::new(file_key, &header);
        Ok(DecryptReader {
            inner,
            cipher,
            header_bytes,
            header,
            block_size,
            block_count,
            plaintext_len,
            pos: 0,
            cached_index: None,
            cache: Zeroizing::new(Vec::with_capacity(sealed as usize)),
        })
    }

    pub fn header(&self) -> &Header {
        &self.header
    }

    /// Plaintext length, known from the ciphertext length alone. It is only
    /// trustworthy once the final block has been authenticated (for example
    /// with [`DecryptReader::verify_all`] or by reading to the end).
    pub fn plaintext_len(&self) -> u64 {
        self.plaintext_len
    }

    pub fn block_count(&self) -> u64 {
        self.block_count
    }

    /// Decrypt block `index` and return its plaintext.
    pub fn block(&mut self, index: u64) -> Result<&[u8]> {
        if self.cached_index != Some(index) {
            if index >= self.block_count {
                return Err(Error::Format("block index out of range"));
            }
            let sealed = self.block_size + TAG_LEN as u64;
            let last = index == self.block_count - 1;
            let len = if last {
                self.plaintext_len - index * self.block_size + TAG_LEN as u64
            } else {
                sealed
            };
            self.cached_index = None;
            self.cache.clear();
            self.cache.resize(len as usize, 0);
            self.inner
                .seek(SeekFrom::Start(HEADER_LEN as u64 + index * sealed))?;
            self.inner
                .read_exact(&mut self.cache)
                .map_err(|_| Error::Authentication)?;
            self.cipher
                .open(index as u32, last, &self.header_bytes, &mut self.cache)?;
            self.cached_index = Some(index);
        }
        Ok(&self.cache)
    }

    /// Authenticate every block (for example before trusting the length or
    /// before deleting an original, INV-D4).
    pub fn verify_all(&mut self) -> Result<()> {
        for i in 0..self.block_count {
            self.block(i)?;
        }
        Ok(())
    }
}

impl<R: Read + Seek> Read for DecryptReader<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.plaintext_len || out.is_empty() {
            // Make sure the end really is the end: the final block must
            // authenticate as final before we report EOF.
            if self.pos >= self.plaintext_len && !out.is_empty() {
                self.block(self.block_count - 1)?;
            }
            return Ok(0);
        }
        let index = self.pos / self.block_size;
        let offset = (self.pos % self.block_size) as usize;
        let block = self.block(index)?;
        let n = (block.len() - offset).min(out.len());
        out[..n].copy_from_slice(&block[offset..offset + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl<R: Read + Seek> Seek for DecryptReader<R> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let new = match to {
            SeekFrom::Start(p) => Some(p),
            SeekFrom::End(d) => self.plaintext_len.checked_add_signed(d),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
        };
        match new {
            Some(p) => {
                self.pos = p;
                Ok(p)
            }
            None => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "seek before start",
            )),
        }
    }
}

/// Encrypt a whole buffer (convenience for tests and small files).
pub fn encrypt_to_vec(
    file_key: &SecretKey,
    file_id: Id,
    kind: StreamKind,
    params: Params,
    plaintext: &[u8],
) -> Vec<u8> {
    let sealed = params.block_size() + TAG_LEN;
    let blocks = plaintext.len().div_ceil(params.block_size()).max(1);
    let out = Vec::with_capacity(HEADER_LEN + blocks * sealed);
    let mut w = EncryptWriter::new(out, file_key, file_id, kind, params).expect("valid params");
    w.write_all(plaintext)
        .expect("writing to a Vec cannot fail");
    w.finish().expect("writing to a Vec cannot fail")
}

/// Decrypt and authenticate a whole container held in memory.
pub fn decrypt_from_slice(
    file_key: &SecretKey,
    file_id: &Id,
    kind: StreamKind,
    data: &[u8],
) -> Result<Vec<u8>> {
    let mut r = DecryptReader::new(io::Cursor::new(data), file_key, file_id, kind)?;
    let mut out = Vec::with_capacity(r.plaintext_len() as usize);
    r.read_to_end(&mut out).map_err(|_| Error::Authentication)?;
    Ok(out)
}
