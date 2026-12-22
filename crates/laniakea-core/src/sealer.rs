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
