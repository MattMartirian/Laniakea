//! The key guardian and its protocol (docs/process-isolation.md, part 2).
//!
//! The guardian is a separate process that alone holds zone keys. The service
//! never sees one: it sends the guardian a zone header and a password to unlock,
//! and then asks it to seal and open file containers. The wire format is the
//! media worker's frame (a JSON header and a payload), over the guardian's
//! stdin and stdout, which are anonymous pipes only the service holds.
//!
//! File keys are wrapped directly by the key of their zone, or by that of the folder
//! or file with a password of its own. The service receives the zone's index key, so
//! it can open that zone's index database. Closing that gap is a follow-up.

pub mod client;
pub mod memory;
pub mod service;

use serde::{Deserialize, Serialize};

pub use laniakea_worker::{MAX_HEADER, ProtocolError, read_frame, write_frame};

/// Largest payload either side sends: a thumbnail, or some blocks of a file. A whole file never goes in one piece.
pub const MAX_PAYLOAD: u64 = 32 * 1024 * 1024;

/// Which of a file's two streams.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stream {
    Content,
    Thumbnail,
}

/// Argon2id cost for a new password slot. The service picks it (calibration is its job); the guardian
/// refuses anything under the floor or over the ceiling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kdf {
    pub m_kib: u32,
    pub t: u32,
    pub p: u32,
}

/// What the service asks. Hex strings carry ids and keys; secrets and file bytes travel as the payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    /// Payload: the password. `header` is the encoded zone header, in hex.
    Unlock { header: String },
    /// Payload: a password. Does the work of checking it against a slot of this cost, and nothing else: a failed unlock
    /// that had fewer slots to check takes as long as the others (INV-S6).
    Spend { kdf: Kdf },
    /// Payload: the new master password. Makes the master key and a master header; the reply payload is the
    /// encoded header. The master stays unlocked.
    CreateMaster { kdf: Kdf },
    /// Payload: the master password. `header` is the encoded master header, in hex.
    UnlockMaster { header: String },
    /// Makes a zone the master key opens. The payload is the zone's own password when `own_password` is set,
    /// else empty. The master must be unlocked. The reply payload is the encoded zone header, and the new zone
    /// is unlocked.
    CreateZone { own_password: Option<Kdf> },
    /// Opens a zone with the master key (it must be unlocked). `header` is the encoded zone header, in hex.
    UnlockWithMaster { header: String },
    /// Makes the master key that is unlocked the one that opens a zone, which must be unlocked too: the zone came from
    /// another library. Its own password stays. The reply payload is the new zone header.
    AdoptZone { header: String },
    /// Forget the master key only. Zones that are open stay open.
    LockMaster,
    /// Forget one zone's key.
    Lock { zone: String },
    /// Forget every key, the master key included.
    LockAll,
    /// A fresh random file key, wrapped by the zone key; the reply payload is the wrapped key.
    NewFileKey { zone: String, file: String },
    /// The same file key, wrapped by the key of another zone: the file changes zone without being encrypted again
    /// (INV-D6). Both zones must be unlocked. The reply payload is the wrapped key.
    Rewrap { zone: String, to: String, file: String, key: String },
    /// Payload: the plaintext. Reply payload: the encrypted container.
    Seal { zone: String, file: String, stream: Stream, key: String },
    /// Payload: the container. Reply payload: the plaintext.
    Open { zone: String, file: String, stream: Stream, key: String },
    /// Starts sealing the content of a file that comes in pieces. The reply payload is an id for it (8 bytes). The key and
    /// the nonces stay here, so no block can be sealed twice with the same ones.
    SealBegin { zone: String, file: String, key: String },
    /// Payload: the next piece of the plaintext. Reply payload: what is ready of the container, in order.
    SealMore { sealing: u64 },
    /// Payload: the last piece (it may be empty). Reply payload: the rest of the container.
    SealEnd { sealing: u64 },
    /// Forgets a container that will not be finished.
    SealDrop { sealing: u64 },
    /// Payload: consecutive whole blocks of a file's content, from block `first` on. `header` is the container's, in hex,
    /// and `len` the length of all of it. Reply payload: their plaintext.
    OpenBlocks { zone: String, file: String, key: String, header: String, len: u64, first: u64 },
    /// The zone's SQLCipher raw key, as the reply payload.
    IndexKey { zone: String },
    /// Payload: the master password, checked against `master_header` (hex). Makes the key of a new backup, which that same
    /// password opens. The reply payload is the encoded backup header, then the key: the service encrypts the backup
    /// itself, and the zones in it are still under keys of their own.
    CreateBackup { master_header: String, kdf: Kdf },
    /// Payload: the password of a backup. `header` is the encoded backup header, in hex. The reply payload is its key.
    OpenBackup { header: String },
    /// Payload: `pack(old password, new password)`. Checks the old master password against `header` (the encoded
    /// master header, in hex), rewraps the master key under the new one, and replies with the new header. No
    /// zone is touched: each keeps its master slot.
    ChangeMasterPassword { header: String, kdf: Kdf },
    /// Payload: `pack(current, new)`. `current` must be the zone's own password or, when `master_header` is
    /// given, the master password. With `kdf` the zone gets `new` as its own password; without, its own
    /// password is removed (and `new` is ignored). Replies with the new zone header; keys in memory do not change.
    ChangeZonePassword { header: String, master_header: Option<String>, kdf: Option<Kdf> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum Reply {
    Done,
    Unlocked {
        zone: String,
    },
    /// The master key is open. `master` is the id of the master header, in hex.
    MasterUnlocked {
        master: String,
    },
    Failed {
        failure: Failure,
    },
}

/// Why the guardian refused. Never names a file or carries a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "snake_case")]
pub enum Failure {
    /// The zone is not unlocked.
    #[error("locked")]
    Locked,
    /// Wrong password, or a damaged keyslot (the two look the same on purpose).
    #[error("wrong_password")]
    WrongPassword,
    /// The request does not make sense.
    #[error("bad_request")]
    BadRequest,
    /// The data did not authenticate: wrong file, wrong key, or modified bytes.
    #[error("corrupt")]
    Corrupt,
    #[error("internal")]
    Internal,
}

/// True when `bytes` parse as a zone header. Reads no key: it only lets a caller tell a whole header from garbage.
pub fn is_zone_header(bytes: &[u8]) -> bool {
    laniakea_crypto::zone::ZoneHeader::decode(bytes).is_ok()
}

/// True when a zone header has a password of its own besides the master key.
pub fn has_own_password(bytes: &[u8]) -> bool {
    laniakea_crypto::zone::ZoneHeader::decode(bytes).is_ok_and(|header| header.password_params().is_some())
}

/// True when `bytes` parse as a master header.
pub fn is_master_header(bytes: &[u8]) -> bool {
    laniakea_crypto::master::MasterHeader::decode(bytes).is_ok()
}

/// Two secrets in one payload: a length, the first, then the second.
pub fn pack(first: &[u8], second: &[u8]) -> zeroize::Zeroizing<Vec<u8>> {
    let mut out = Vec::with_capacity(4 + first.len() + second.len());
    out.extend_from_slice(&(first.len() as u32).to_le_bytes());
    out.extend_from_slice(first);
    out.extend_from_slice(second);
    zeroize::Zeroizing::new(out)
}

pub(crate) fn unpack(payload: &[u8]) -> Option<(&[u8], &[u8])> {
    let len = u32::from_le_bytes(payload.get(..4)?.try_into().ok()?) as usize;
    let rest = payload.get(4..)?;
    (rest.len() >= len).then(|| rest.split_at(len))
}

pub(crate) fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn from_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok()).collect()
}

pub(crate) fn id_from_hex(text: &str) -> Option<laniakea_crypto::keys::Id> {
    from_hex(text)?.try_into().ok()
}
