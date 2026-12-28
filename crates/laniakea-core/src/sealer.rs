//! Who seals and opens the files of a protected zone. In the app it is the key guardian, a separate process
//! that holds the zone keys; this crate never sees a key. Tests use a stand-in.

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
    /// The encrypted container for `plaintext`.
    fn seal(&self, zone: ZoneKind, file: &str, stream: SealStream, wrapped_key: &[u8], plaintext: &[u8]) -> Result<Vec<u8>>;
    /// The plaintext of a container. Fails if it was modified, or belongs to another file or zone.
    fn open(&self, zone: ZoneKind, file: &str, stream: SealStream, wrapped_key: &[u8], container: &[u8]) -> Result<Vec<u8>>;
}

/// For work that only touches Public, where nothing is sealed.
pub(crate) struct NoSealer;

impl Sealer for NoSealer {
    fn new_file_key(&self, _: ZoneKind, _: &str) -> Result<Vec<u8>> {
        Err(crate::error::Error::Locked)
    }
    fn seal(&self, _: ZoneKind, _: &str, _: SealStream, _: &[u8], _: &[u8]) -> Result<Vec<u8>> {
        Err(crate::error::Error::Locked)
    }
    fn open(&self, _: ZoneKind, _: &str, _: SealStream, _: &[u8], _: &[u8]) -> Result<Vec<u8>> {
        Err(crate::error::Error::Locked)
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use std::sync::Mutex;

    use super::*;
    use crate::error::Error;

    /// XOR with a per-file byte: not secure, only enough to tell sealed from plain in tests.
    pub(crate) struct FakeSealer(pub Mutex<u8>);

    impl Sealer for FakeSealer {
        fn new_file_key(&self, _: ZoneKind, _: &str) -> Result<Vec<u8>> {
            let mut next = self.0.lock().unwrap();
            *next = next.wrapping_add(1);
            Ok(vec![*next])
        }
        fn seal(&self, _: ZoneKind, file: &str, _: SealStream, key: &[u8], plain: &[u8]) -> Result<Vec<u8>> {
            let mut out = file.as_bytes().to_vec();
            out.extend(plain.iter().map(|b| b ^ key[0] ^ 0x5a));
            Ok(out)
        }
        fn open(&self, _: ZoneKind, file: &str, _: SealStream, key: &[u8], container: &[u8]) -> Result<Vec<u8>> {
            let body = container.strip_prefix(file.as_bytes()).ok_or(Error::VerifyFailed)?;
            Ok(body.iter().map(|b| b ^ key[0] ^ 0x5a).collect())
        }
    }
}
