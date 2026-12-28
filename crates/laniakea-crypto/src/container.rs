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
    /// The whole content of a backup (see `backup`).
    Backup = 3,
}

impl StreamKind {
    fn from_u8(v: u8) -> Result<Self> {
        match v {
            1 => Ok(StreamKind::Content),
            2 => Ok(StreamKind::Thumbnail),
            3 => Ok(StreamKind::Backup),
            _ => Err(Error::Format("unknown stream kind")),
        }
    }

    fn purpose(self) -> SubkeyPurpose {
        match self {
            StreamKind::Content => SubkeyPurpose::FileContent,
            StreamKind::Thumbnail => SubkeyPurpose::FileThumbnail,
            StreamKind::Backup => SubkeyPurpose::Backup,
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
    pub const DEFAULT: Params = Params { algorithm: Algorithm::XChaCha20Poly1305, block_log2: 16 };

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
        Header { params, kind, file_id, nonce_prefix }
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
        if nonce_prefix[algorithm.prefix_len()..].iter().any(|&b| b != 0) || h[44..48].iter().any(|&b| b != 0) {
            return Err(Error::Format("non-zero reserved bytes"));
        }
        Ok(Header { params: Params { algorithm, block_log2 }, kind, file_id, nonce_prefix })
    }
}

/// Where the blocks of a container are. Worked out from its header and its length, so it takes no key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    block_size: u64,
    pub blocks: u64,
    /// Only trustworthy once the final block has been authenticated.
    pub plaintext_len: u64,
}

impl Shape {
    pub fn new(params: Params, container_len: u64) -> Result<Self> {
        let block_size = params.block_size() as u64;
        let sealed = block_size + TAG_LEN as u64;
        // There is always at least one (final) block, even for empty files.
        let body = container_len.checked_sub(HEADER_LEN as u64).filter(|body| *body >= TAG_LEN as u64).ok_or(Error::Authentication)?;
        let blocks = body.div_ceil(sealed);
        let last_sealed = body - (blocks - 1) * sealed;
        if last_sealed < TAG_LEN as u64 || blocks - 1 > u64::from(u32::MAX) {
            return Err(Error::Authentication);
        }
        Ok(Shape { block_size, blocks, plaintext_len: body - blocks * TAG_LEN as u64 })
    }

    /// The bytes of the container that hold these blocks.
    pub fn sealed(&self, blocks: std::ops::Range<u64>) -> std::ops::Range<u64> {
        let at = |block: u64| match block < self.blocks {
            true => HEADER_LEN as u64 + block * (self.block_size + TAG_LEN as u64),
            false => HEADER_LEN as u64 + self.plaintext_len + self.blocks * TAG_LEN as u64,
        };
        at(blocks.start)..at(blocks.end)
    }

    /// The block that holds a byte of the plaintext.
    pub fn block_of(&self, pos: u64) -> u64 {
        pos / self.block_size
    }

    /// Where in the plaintext a block starts.
    pub fn start(&self, block: u64) -> u64 {
        block * self.block_size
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
                Cipher::XChaCha(StreamBE32::from_aead(aead, prefix.try_into().expect("19-byte prefix")))
            }
            Algorithm::Aes256Gcm => {
                let aead = Aes256Gcm::new(key.expose().into());
                Cipher::Aes(Box::new(StreamBE32::from_aead(aead, prefix.try_into().expect("7-byte prefix"))))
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

/// One block in memory, plain or sealed.
type Block = Zeroizing<Vec<u8>>;

/// Runs `work` on every block, on several threads when there is more than one. Each block has its own index and nonce,
/// so the order in which they are done changes nothing.
fn each_block(blocks: &mut [Block], work: impl Fn(usize, &mut Vec<u8>) -> Result<()> + Sync) -> Result<()> {
    #[cfg(feature = "parallel")]
    if blocks.len() > 1 {
        use rayon::prelude::*;
        return blocks.par_iter_mut().enumerate().try_for_each(|(i, block)| work(i, block));
    }
    blocks.iter_mut().enumerate().try_for_each(|(i, block)| work(i, block))
}

/// Streaming encryptor. Write plaintext, then call [`EncryptWriter::finish`].
/// Memory use is one block, whatever the file size, or as many as [`EncryptWriter::with_batch`] says.
pub struct EncryptWriter<W: Write> {
    inner: W,
    cipher: Cipher,
    header: [u8; HEADER_LEN],
    block_size: usize,
    /// Blocks sealed at a time.
    batch: usize,
    /// The first `used` hold plaintext, all of them full but maybe the last one. The rest wait to be used again.
    blocks: Vec<Block>,
    used: usize,
    /// Index of the first of them in the container.
    next_index: u64,
}

impl<W: Write> EncryptWriter<W> {
    /// Start a container. Writes the header immediately.
    pub fn new(mut inner: W, file_key: &SecretKey, file_id: Id, kind: StreamKind, params: Params) -> Result<Self> {
        if !(MIN_BLOCK_LOG2..=MAX_BLOCK_LOG2).contains(&params.block_log2) {
            return Err(Error::Format("block size out of range"));
        }
        let header = Header::new(params, kind, file_id);
        let cipher = Cipher::new(file_key, &header);
        let header = header.encode();
        inner.write_all(&header)?;
        let block_size = params.block_size();
        let first = Zeroizing::new(Vec::with_capacity(block_size + TAG_LEN));
        Ok(EncryptWriter { inner, cipher, header, block_size, batch: 1, blocks: vec![first], used: 1, next_index: 0 })
    }

    /// Seals `blocks` blocks at a time, on several threads. What is written is the same.
    pub fn with_batch(mut self, blocks: usize) -> Self {
        self.batch = blocks.max(1);
        self
    }

    /// Seals and writes the blocks in use. With `end`, the last of them is the last of the container.
    fn seal_and_write(&mut self, end: bool) -> Result<()> {
        let (first, used) = (self.next_index, self.used);
        u32::try_from(first + used as u64 - 1).map_err(|_| Error::TooLarge)?;
        let (cipher, header) = (&self.cipher, &self.header);
        each_block(&mut self.blocks[..used], |i, block| {
            cipher.seal((first + i as u64) as u32, end && i + 1 == used, header, block);
            Ok(())
        })?;
        for block in &mut self.blocks[..used] {
            self.inner.write_all(block)?;
            block.clear();
        }
        self.next_index += used as u64;
        self.used = 1;
        Ok(())
    }

    /// The writer the container goes to, for a caller that takes what is ready out of it.
    pub fn get_mut(&mut self) -> &mut W {
        &mut self.inner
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
            // Full blocks are only sealed once we know more data follows,
            // because the final block must carry the last-block flag.
            if self.blocks[self.used - 1].len() == self.block_size {
                if self.used == self.batch {
                    self.seal_and_write(false)?;
                } else {
                    if self.blocks.len() == self.used {
                        self.blocks.push(Zeroizing::new(Vec::with_capacity(self.block_size + TAG_LEN)));
                    }
                    self.used += 1;
                }
            }
            let block = &mut self.blocks[self.used - 1];
            let take = (self.block_size - block.len()).min(data.len());
            block.extend_from_slice(&data[..take]);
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
/// decrypted block is cached. One meant to be read from end to end can take
/// several blocks at a time, see [`DecryptReader::with_batch`].
pub struct DecryptReader<R: Read + Seek> {
    inner: R,
    cipher: Cipher,
    header_bytes: [u8; HEADER_LEN],
    header: Header,
    block_size: u64,
    block_count: u64,
    plaintext_len: u64,
    pos: u64,
    /// Blocks opened at a time.
    batch: u64,
    /// The blocks in `cache`, by index.
    cached: std::ops::Range<u64>,
    cache: Vec<Block>,
}

impl<R: Read + Seek> DecryptReader<R> {
    /// Open a container. Only the header is read here; blocks are
    /// authenticated when they are read. `expected_file_id` and
    /// `expected_kind` come from the encrypted index, so a container swapped
    /// for another file's is rejected.
    pub fn new(mut inner: R, file_key: &SecretKey, expected_file_id: &Id, expected_kind: StreamKind) -> Result<Self> {
        let total_len = inner.seek(SeekFrom::End(0))?;
        inner.seek(SeekFrom::Start(0))?;
        let mut header_bytes = [0u8; HEADER_LEN];
        inner.read_exact(&mut header_bytes).map_err(|_| Error::Format("container shorter than its header"))?;
        let header = Header::decode(&header_bytes)?;
        if &header.file_id != expected_file_id || header.kind != expected_kind {
            return Err(Error::Authentication);
        }
        let Shape { block_size, blocks: block_count, plaintext_len } = Shape::new(header.params, total_len)?;
        let cipher = Cipher::new(file_key, &header);
        Ok(DecryptReader { inner, cipher, header_bytes, header, block_size, block_count, plaintext_len, pos: 0, batch: 1, cached: 0..0, cache: Vec::new() })
    }

    /// Opens `blocks` blocks at a time, on several threads, for a container that is read in order.
    pub fn with_batch(mut self, blocks: usize) -> Self {
        self.batch = blocks.max(1) as u64;
        self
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
        if !self.cached.contains(&index) {
            if index >= self.block_count {
                return Err(Error::Format("block index out of range"));
            }
            self.load(index)?;
        }
        Ok(&self.cache[(index - self.cached.start) as usize])
    }

    /// Reads and opens the blocks from `first` on, as many as a batch has.
    fn load(&mut self, first: u64) -> Result<()> {
        // Whatever fails, nothing that was not authenticated is ever taken for a block.
        self.cached = 0..0;
        let end = (first + self.batch).min(self.block_count);
        let count = (end - first) as usize;
        self.cache.resize_with(count.max(self.cache.len()), Block::default);
        let sealed = self.block_size + TAG_LEN as u64;
        self.inner.seek(SeekFrom::Start(HEADER_LEN as u64 + first * sealed))?;
        for (index, block) in (first..end).zip(&mut self.cache) {
            let last = index == self.block_count - 1;
            let len = if last { self.plaintext_len - index * self.block_size + TAG_LEN as u64 } else { sealed };
            block.resize(len as usize, 0);
            self.inner.read_exact(block).map_err(|_| Error::Authentication)?;
        }
        let (cipher, header, block_count) = (&self.cipher, &self.header_bytes, self.block_count);
        each_block(&mut self.cache[..count], |i, block| {
            let index = first + i as u64;
            cipher.open(index as u32, index == block_count - 1, header, block)
        })?;
        self.cached = first..end;
        Ok(())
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
            None => Err(io::Error::new(io::ErrorKind::InvalidInput, "seek before start")),
        }
    }
}

/// Encrypt a whole buffer (convenience for tests and small files).
pub fn encrypt_to_vec(file_key: &SecretKey, file_id: Id, kind: StreamKind, params: Params, plaintext: &[u8]) -> Vec<u8> {
    let sealed = params.block_size() + TAG_LEN;
    let blocks = plaintext.len().div_ceil(params.block_size()).max(1);
    let out = Vec::with_capacity(HEADER_LEN + blocks * sealed);
    let mut w = EncryptWriter::new(out, file_key, file_id, kind, params).expect("valid params");
    w.write_all(plaintext).expect("writing to a Vec cannot fail");
    w.finish().expect("writing to a Vec cannot fail")
}

/// Consecutive whole blocks of a container, from block `first` on.
pub struct SealedPart<'a> {
    pub header: &'a [u8],
    /// Length of the whole container, which tells which block is the last.
    pub container_len: u64,
    pub first: u64,
    pub blocks: &'a [u8],
}

/// Decrypts some consecutive blocks of a container. Whoever joins several of these calls has to ask for every block up to the last, or a container
/// that was cut short goes unnoticed.
pub fn open_blocks(file_key: &SecretKey, file_id: &Id, kind: StreamKind, part: SealedPart<'_>) -> Result<Vec<u8>> {
    let header_bytes: &[u8; HEADER_LEN] = part.header.try_into().map_err(|_| Error::Authentication)?;
    let header = Header::decode(header_bytes)?;
    if &header.file_id != file_id || header.kind != kind {
        return Err(Error::Authentication);
    }
    let shape = Shape::new(header.params, part.container_len)?;
    let cipher = Cipher::new(file_key, &header);
    let mut out = Vec::with_capacity(part.blocks.len());
    let mut block = Block::default();
    for (index, bytes) in (part.first..).zip(part.blocks.chunks(header.params.block_size() + TAG_LEN)) {
        let place = shape.sealed(index..index + 1);
        if index >= shape.blocks || bytes.len() as u64 != place.end - place.start {
            return Err(Error::Authentication);
        }
        block.clear();
        block.extend_from_slice(bytes);
        cipher.open(index as u32, index == shape.blocks - 1, header_bytes, &mut block)?;
        out.extend_from_slice(&block);
    }
    Ok(out)
}

/// Decrypt and authenticate a whole container held in memory.
pub fn decrypt_from_slice(file_key: &SecretKey, file_id: &Id, kind: StreamKind, data: &[u8]) -> Result<Vec<u8>> {
    let mut r = DecryptReader::new(io::Cursor::new(data), file_key, file_id, kind)?;
    let mut out = Vec::with_capacity(r.plaintext_len() as usize);
    r.read_to_end(&mut out).map_err(|_| Error::Authentication)?;
    Ok(out)
}
