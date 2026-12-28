//! Who seals and opens the files of a protected zone. In the app it is the key guardian, a separate process
//! that holds the zone keys; this crate never sees a key. Tests use a stand-in.

use laniakea_crypto::container::SealedPart;

use crate::error::Result;
use crate::model::ZoneKind;

/// Which stream of an item is meant (the guardian keeps them apart in the cipher's associated data).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SealStream {
    Content,
    Thumbnail,
}

pub trait Sealer: Send + Sync {
    /// A fresh file key for item `file`, wrapped by the zone key. The wrapped key goes in the index.
    fn new_file_key(&self, zone: ZoneKind, file: &str) -> Result<Vec<u8>>;
    /// The file key of an item, wrapped by the key of zone `to`: what lets the sealed file go there as it is.
    fn rewrap(&self, zone: ZoneKind, to: ZoneKind, file: &str, wrapped_key: &[u8]) -> Result<Vec<u8>>;
    /// The encrypted container for `plaintext`, which is small: a thumbnail.
    fn seal(&self, zone: ZoneKind, file: &str, stream: SealStream, wrapped_key: &[u8], plaintext: &[u8]) -> Result<Vec<u8>>;
    /// The plaintext of a small container. Fails if it was modified, or belongs to another file or zone.
    fn open(&self, zone: ZoneKind, file: &str, stream: SealStream, wrapped_key: &[u8], container: &[u8]) -> Result<Vec<u8>>;
    /// Starts the container of a file's content, which comes in pieces.
    fn begin_seal(&self, zone: ZoneKind, file: &str, wrapped_key: &[u8]) -> Result<Box<dyn Sealing + '_>>;
    /// The plaintext of some blocks of a file's content.
    fn open_blocks(&self, zone: ZoneKind, file: &str, wrapped_key: &[u8], part: SealedPart<'_>) -> Result<Vec<u8>>;
}

/// A container being made. What the calls return, joined in order, is the container.
pub trait Sealing {
    fn write(&mut self, plaintext: &[u8]) -> Result<Vec<u8>>;
    fn finish(self: Box<Self>) -> Result<Vec<u8>>;
}

impl<S: Sealer + ?Sized> Sealer for &S {
    fn new_file_key(&self, zone: ZoneKind, file: &str) -> Result<Vec<u8>> {
        (**self).new_file_key(zone, file)
    }
    fn rewrap(&self, zone: ZoneKind, to: ZoneKind, file: &str, wrapped_key: &[u8]) -> Result<Vec<u8>> {
        (**self).rewrap(zone, to, file, wrapped_key)
    }
    fn seal(&self, zone: ZoneKind, file: &str, stream: SealStream, wrapped_key: &[u8], plaintext: &[u8]) -> Result<Vec<u8>> {
        (**self).seal(zone, file, stream, wrapped_key, plaintext)
    }
    fn open(&self, zone: ZoneKind, file: &str, stream: SealStream, wrapped_key: &[u8], container: &[u8]) -> Result<Vec<u8>> {
        (**self).open(zone, file, stream, wrapped_key, container)
    }
    fn begin_seal(&self, zone: ZoneKind, file: &str, wrapped_key: &[u8]) -> Result<Box<dyn Sealing + '_>> {
        (**self).begin_seal(zone, file, wrapped_key)
    }
    fn open_blocks(&self, zone: ZoneKind, file: &str, wrapped_key: &[u8], part: SealedPart<'_>) -> Result<Vec<u8>> {
        (**self).open_blocks(zone, file, wrapped_key, part)
    }
}

/// For work that only touches Public, where nothing is sealed.
pub struct NoSealer;

impl Sealer for NoSealer {
    fn new_file_key(&self, _: ZoneKind, _: &str) -> Result<Vec<u8>> {
        Err(crate::error::Error::Locked)
    }
    fn rewrap(&self, _: ZoneKind, _: ZoneKind, _: &str, _: &[u8]) -> Result<Vec<u8>> {
        Err(crate::error::Error::Locked)
    }
    fn seal(&self, _: ZoneKind, _: &str, _: SealStream, _: &[u8], _: &[u8]) -> Result<Vec<u8>> {
        Err(crate::error::Error::Locked)
    }
    fn open(&self, _: ZoneKind, _: &str, _: SealStream, _: &[u8], _: &[u8]) -> Result<Vec<u8>> {
        Err(crate::error::Error::Locked)
    }
    fn begin_seal(&self, _: ZoneKind, _: &str, _: &[u8]) -> Result<Box<dyn Sealing + '_>> {
        Err(crate::error::Error::Locked)
    }
    fn open_blocks(&self, _: ZoneKind, _: &str, _: &[u8], _: SealedPart<'_>) -> Result<Vec<u8>> {
        Err(crate::error::Error::Locked)
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use std::io::Write;
    use std::sync::Mutex;

    use laniakea_crypto::container::{EncryptWriter, Params, StreamKind, decrypt_from_slice, encrypt_to_vec, open_blocks};
    use laniakea_crypto::keys::{Id, SecretKey};

    use super::*;
    use crate::error::Error;

    /// Makes real containers, but the "wrapped key" of each file is one byte that anybody could guess.
    pub(crate) struct FakeSealer(pub Mutex<u8>);

    fn key(wrapped: &[u8]) -> SecretKey {
        SecretKey::from_bytes([wrapped[0]; 32])
    }

    fn id(file: &str) -> Id {
        std::array::from_fn(|n| u8::from_str_radix(&file[2 * n..2 * n + 2], 16).unwrap())
    }

    fn kind(stream: SealStream) -> StreamKind {
        match stream {
            SealStream::Content => StreamKind::Content,
            SealStream::Thumbnail => StreamKind::Thumbnail,
        }
    }

    /// Seals well, but what it opens is not what was sealed.
    pub(crate) struct BrokenSealer(pub FakeSealer);

    impl Sealer for BrokenSealer {
        fn new_file_key(&self, zone: ZoneKind, file: &str) -> Result<Vec<u8>> {
            self.0.new_file_key(zone, file)
        }
        fn rewrap(&self, zone: ZoneKind, to: ZoneKind, file: &str, wrapped: &[u8]) -> Result<Vec<u8>> {
            self.0.rewrap(zone, to, file, wrapped)
        }
        fn seal(&self, zone: ZoneKind, file: &str, stream: SealStream, wrapped: &[u8], plain: &[u8]) -> Result<Vec<u8>> {
            self.0.seal(zone, file, stream, wrapped, plain)
        }
        fn open(&self, _: ZoneKind, _: &str, _: SealStream, _: &[u8], _: &[u8]) -> Result<Vec<u8>> {
            Err(Error::VerifyFailed)
        }
        fn begin_seal(&self, zone: ZoneKind, file: &str, wrapped: &[u8]) -> Result<Box<dyn Sealing + '_>> {
            self.0.begin_seal(zone, file, wrapped)
        }
        fn open_blocks(&self, zone: ZoneKind, file: &str, wrapped: &[u8], part: SealedPart<'_>) -> Result<Vec<u8>> {
            let mut plain = self.0.open_blocks(zone, file, wrapped, part)?;
            plain.iter_mut().for_each(|b| *b ^= 1);
            Ok(plain)
        }
    }

    struct FakeSealing(EncryptWriter<Vec<u8>>);

    impl Sealing for FakeSealing {
        fn write(&mut self, plain: &[u8]) -> Result<Vec<u8>> {
            self.0.write_all(plain)?;
            Ok(std::mem::take(self.0.get_mut()))
        }
        fn finish(self: Box<Self>) -> Result<Vec<u8>> {
            Ok(self.0.finish().unwrap())
        }
    }

    impl Sealer for FakeSealer {
        fn new_file_key(&self, _: ZoneKind, _: &str) -> Result<Vec<u8>> {
            let mut next = self.0.lock().unwrap();
            *next = next.wrapping_add(1);
            Ok(vec![*next])
        }
        fn rewrap(&self, _: ZoneKind, _: ZoneKind, _: &str, wrapped: &[u8]) -> Result<Vec<u8>> {
            Ok(wrapped.to_vec())
        }
        fn seal(&self, _: ZoneKind, file: &str, stream: SealStream, wrapped: &[u8], plain: &[u8]) -> Result<Vec<u8>> {
            Ok(encrypt_to_vec(&key(wrapped), id(file), kind(stream), Params::DEFAULT, plain))
        }
        fn open(&self, _: ZoneKind, file: &str, stream: SealStream, wrapped: &[u8], container: &[u8]) -> Result<Vec<u8>> {
            decrypt_from_slice(&key(wrapped), &id(file), kind(stream), container).map_err(|_| Error::VerifyFailed)
        }
        fn begin_seal(&self, _: ZoneKind, file: &str, wrapped: &[u8]) -> Result<Box<dyn Sealing + '_>> {
            Ok(Box::new(FakeSealing(EncryptWriter::new(Vec::new(), &key(wrapped), id(file), StreamKind::Content, Params::DEFAULT).unwrap())))
        }
        fn open_blocks(&self, _: ZoneKind, file: &str, wrapped: &[u8], part: SealedPart<'_>) -> Result<Vec<u8>> {
            open_blocks(&key(wrapped), &id(file), StreamKind::Content, part).map_err(|_| Error::VerifyFailed)
        }
    }
}
