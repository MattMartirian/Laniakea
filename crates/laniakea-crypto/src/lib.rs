//! Laniakea encryption core.
//!
//! This crate is small on purpose and does no network I/O. It only combines
//! audited RustCrypto primitives; it never implements a primitive itself
//! (GDD INV-S8). The on-disk formats it defines are described in
//! `docs/crypto-format.md`.
//!
//! Modules:
//! - [`keys`]: 256-bit secret keys, HKDF subkeys with domain labels, key wrapping.
//! - [`container`]: block-encrypted file container (STREAM construction) with random access.
//! - [`backup`]: the password slot and the stream of a backup file.
//! - [`password`]: Argon2id parameters, limits and calibration.
//! - [`zone`]: zone header with independent keyslots (password, recovery, master).
//! - [`master`]: the master header, holding the master key wrapped by the user's master password.

pub mod backup;
pub mod container;
pub mod error;
pub mod keys;
pub mod master;
pub mod password;
pub mod zone;

pub use error::{Error, Result};

/// Version of the encrypted formats defined in this crate. Every format
/// binds this number as associated data, so a block or key written for one
/// version can never be accepted as another.
pub const FORMAT_VERSION: u16 = 1;

/// Fill `buf` with bytes from the operating system's CSPRNG.
pub(crate) fn random_bytes(buf: &mut [u8]) {
    // Failure of the OS random source is not recoverable and must never
    // silently produce weak keys or nonces.
    getrandom::fill(buf).expect("operating system random source failed");
}
