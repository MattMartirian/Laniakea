//! Secret keys, HKDF subkeys with domain separation, and key wrapping.
//!
//! Hierarchy (GDD 5.3):
//!
//! ```text
//! password --Argon2id--> slot KEK --wrap(PasswordSlot)--> zone key
//! recovery key (256 bit) ------------wrap(RecoverySlot)--> zone key
//! zone key  --wrap(FolderKey)--> folder key --wrap(FileKey)--> file key
//! zone key  --HKDF(IndexDb)--> SQLCipher raw key
//! file key  --HKDF(FileContent | FileThumbnail)--> container keys
//! ```
//!
//! Every derivation and every wrap goes through a fixed purpose label, so a
//! key derived for one purpose can never be confused with a key for another
//! one. Wrapping labels and subkey labels are two separate enums: a wrapping
//! key can never equal a data key.

use chacha20poly1305::{KeyInit, XChaCha20Poly1305, XNonce, aead::AeadInOut};
use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::{Error, FORMAT_VERSION, Result, random_bytes};

/// Length of every secret key in bytes (256 bits).
pub const KEY_LEN: usize = 32;
/// Length of an opaque random identifier (zone, folder, file).
pub const ID_LEN: usize = 16;

/// Opaque random identifier. Never derived from names or paths.
pub type Id = [u8; ID_LEN];

/// Generate a new random identifier.
pub fn new_id() -> Id {
    let mut id = [0u8; ID_LEN];
    random_bytes(&mut id);
    id
}

/// A 256-bit secret key. Zeroed when dropped; never printed.
#[derive(Clone, Zeroize, ZeroizeOnDrop, PartialEq, Eq)]
pub struct SecretKey([u8; KEY_LEN]);

impl core::fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("SecretKey(<redacted>)")
    }
}

/// Purposes for subkeys derived with HKDF-SHA256. Data keys only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubkeyPurpose {
    /// Raw key of the zone's SQLCipher index database. Context: zone id.
    IndexDb,
    /// Key for BLAKE3 keyed hashes of file contents (dedup without leaking
    /// equality across zones, Q-05). Context: zone id.
    ContentHash,
    /// Key of a file's main content stream. Context: algorithm id || file id.
    FileContent,
    /// Key of a file's thumbnail stream. Context: algorithm id || file id.
    FileThumbnail,
}

impl SubkeyPurpose {
    fn label(self) -> &'static [u8] {
        match self {
            SubkeyPurpose::IndexDb => b"laniakea/v1/subkey/index-db",
            SubkeyPurpose::ContentHash => b"laniakea/v1/subkey/content-hash",
            SubkeyPurpose::FileContent => b"laniakea/v1/subkey/file-content",
            SubkeyPurpose::FileThumbnail => b"laniakea/v1/subkey/file-thumbnail",
        }
    }
}

/// Purposes for key wrapping. Each one derives its own wrapping key from
/// the key-encryption key, and is also bound as associated data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WrapPurpose {
    /// Zone key wrapped by the Argon2id output of the zone password.
    PasswordSlot,
    /// Zone key wrapped by the 256-bit recovery key.
    RecoverySlot,
    /// Any key wrapped by the optional master key M.
    MasterSlot,
    /// Folder key wrapped by its parent (zone or folder) key.
    FolderKey,
    /// File key wrapped by its folder key (or by its own password slot).
    FileKey,
}

impl WrapPurpose {
    fn label(self) -> &'static [u8] {
        match self {
            WrapPurpose::PasswordSlot => b"laniakea/v1/wrap/password-slot",
            WrapPurpose::RecoverySlot => b"laniakea/v1/wrap/recovery-slot",
            WrapPurpose::MasterSlot => b"laniakea/v1/wrap/master-slot",
            WrapPurpose::FolderKey => b"laniakea/v1/wrap/folder-key",
            WrapPurpose::FileKey => b"laniakea/v1/wrap/file-key",
        }
    }
}

impl SecretKey {
    /// Generate a fresh random key from the OS CSPRNG.
    pub fn generate() -> Self {
        let mut k = [0u8; KEY_LEN];
        random_bytes(&mut k);
        SecretKey(k)
    }

    /// Wrap raw bytes (for example the output of Argon2id or a decoded
    /// recovery phrase). The caller should zero its own copy.
    pub fn from_bytes(bytes: [u8; KEY_LEN]) -> Self {
        SecretKey(bytes)
    }

    /// Raw key bytes. Only for passing to a primitive.
    pub fn expose(&self) -> &[u8; KEY_LEN] {
        &self.0
    }

    /// Derive a data subkey with HKDF-SHA256.
    ///
    /// `info = len(label) || label || context`. Labels are fixed and the
    /// length prefix keeps the encoding unambiguous.
    pub fn derive(&self, purpose: SubkeyPurpose, context: &[u8]) -> SecretKey {
        hkdf_expand(&self.0, purpose.label(), context)
    }

    fn wrapping_key(&self, purpose: WrapPurpose) -> SecretKey {
        hkdf_expand(&self.0, purpose.label(), &[])
    }

    /// SQLCipher raw-key literal (`x'<64 hex>'`) for `PRAGMA key`. SQLCipher
    /// uses a raw key directly and skips its own PBKDF2. Zeroed on drop.
    pub fn sqlcipher_raw_key_literal(&self) -> Zeroizing<String> {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut s = Zeroizing::new(String::with_capacity(3 + 2 * KEY_LEN));
        s.push_str("x'");
        for b in self.0 {
            s.push(HEX[(b >> 4) as usize] as char);
            s.push(HEX[(b & 0xf) as usize] as char);
        }
        s.push('\'');
        s
    }
}

fn hkdf_expand(ikm: &[u8], label: &[u8], context: &[u8]) -> SecretKey {
    // Inputs are uniformly random 256-bit keys, so no extract salt is needed.
    let hk = Hkdf::<Sha256>::new(None, ikm);
    let label_len = [u8::try_from(label.len()).expect("label shorter than 256 bytes")];
    let mut out = [0u8; KEY_LEN];
    hk.expand_multi_info(&[&label_len, label, context], &mut out)
        .expect("32 bytes is a valid HKDF-SHA256 output length");
    SecretKey(out)
}

/// Length of a wrapped key: 24-byte nonce, 32-byte ciphertext, 16-byte tag.
pub const WRAPPED_LEN: usize = 24 + KEY_LEN + 16;

/// A key encrypted under another key. Safe to store on disk.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WrappedKey(pub [u8; WRAPPED_LEN]);

fn wrap_aad(purpose: WrapPurpose, context: &[u8]) -> Vec<u8> {
    let label = purpose.label();
    let mut aad = Vec::with_capacity(4 + 2 + 1 + label.len() + context.len());
    aad.extend_from_slice(b"LNKW");
    aad.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    aad.push(label.len() as u8);
    aad.extend_from_slice(label);
    aad.extend_from_slice(context);
    aad
}

/// Wrap `key` under `kek` with XChaCha20-Poly1305 and a random 192-bit nonce.
///
/// `context` is bound as associated data and must be given again to unwrap:
/// it should hold the ids of the parent and of the wrapped key (and, for
/// password slots, the KDF parameters and salt), so a wrapped key cannot be
/// moved to another place or another file and still open.
pub fn wrap(kek: &SecretKey, purpose: WrapPurpose, context: &[u8], key: &SecretKey) -> WrappedKey {
    let cipher = XChaCha20Poly1305::new(kek.wrapping_key(purpose).expose().into());
    let mut nonce = [0u8; 24];
    random_bytes(&mut nonce);
    let mut buf = Zeroizing::new(Vec::with_capacity(KEY_LEN + 16));
    buf.extend_from_slice(key.expose());
    cipher
        .encrypt_in_place(
            &XNonce::try_from(&nonce[..]).expect("24-byte nonce"),
            &wrap_aad(purpose, context),
            &mut *buf,
        )
        .expect("encrypting 32 bytes cannot fail");
    let mut out = [0u8; WRAPPED_LEN];
    out[..24].copy_from_slice(&nonce);
    out[24..].copy_from_slice(&buf);
    WrappedKey(out)
}

/// Unwrap a key. Fails with [`Error::Authentication`] on a wrong key, wrong
/// purpose, wrong context or any modified byte.
pub fn unwrap(
    kek: &SecretKey,
    purpose: WrapPurpose,
    context: &[u8],
    wrapped: &WrappedKey,
) -> Result<SecretKey> {
    let cipher = XChaCha20Poly1305::new(kek.wrapping_key(purpose).expose().into());
    let (nonce, ct) = wrapped.0.split_at(24);
    let mut buf = Zeroizing::new(ct.to_vec());
    cipher
        .decrypt_in_place(
            &XNonce::try_from(nonce).expect("24-byte nonce"),
            &wrap_aad(purpose, context),
            &mut *buf,
        )
        .map_err(|_| Error::Authentication)?;
    let mut k = [0u8; KEY_LEN];
    k.copy_from_slice(&buf);
    Ok(SecretKey(k))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn purposes_are_domain_separated() {
        let k = SecretKey::generate();
        let a = k.derive(SubkeyPurpose::FileContent, b"ctx");
        let b = k.derive(SubkeyPurpose::FileThumbnail, b"ctx");
        let c = k.derive(SubkeyPurpose::FileContent, b"ctx2");
        assert_ne!(a, b);
        assert_ne!(a, c);
        assert_ne!(a, k);
        assert_eq!(a, k.derive(SubkeyPurpose::FileContent, b"ctx"));
    }

    #[test]
    fn wrap_round_trip_and_binding() {
        let kek = SecretKey::generate();
        let key = SecretKey::generate();
        let w = wrap(&kek, WrapPurpose::FileKey, b"parent|child", &key);
        assert_eq!(
            unwrap(&kek, WrapPurpose::FileKey, b"parent|child", &w).unwrap(),
            key
        );
        // Wrong context, purpose or KEK all fail the same way.
        assert_eq!(
            unwrap(&kek, WrapPurpose::FileKey, b"parent|other", &w),
            Err(Error::Authentication)
        );
        assert_eq!(
            unwrap(&kek, WrapPurpose::FolderKey, b"parent|child", &w),
            Err(Error::Authentication)
        );
        assert_eq!(
            unwrap(
                &SecretKey::generate(),
                WrapPurpose::FileKey,
                b"parent|child",
                &w
            ),
            Err(Error::Authentication)
        );
        // Any modified byte fails.
        for i in 0..WRAPPED_LEN {
            let mut bad = w.clone();
            bad.0[i] ^= 0x01;
            assert_eq!(
                unwrap(&kek, WrapPurpose::FileKey, b"parent|child", &bad),
                Err(Error::Authentication)
            );
        }
    }

    #[test]
    fn wraps_use_fresh_nonces() {
        let kek = SecretKey::generate();
        let key = SecretKey::generate();
        assert_ne!(
            wrap(&kek, WrapPurpose::FileKey, b"", &key),
            wrap(&kek, WrapPurpose::FileKey, b"", &key)
        );
    }

    #[test]
    fn sqlcipher_literal_format() {
        let k = SecretKey::from_bytes([0xab; 32]);
        let s = k.sqlcipher_raw_key_literal();
        assert_eq!(s.len(), 67);
        assert!(s.starts_with("x'abab") && s.ends_with("ab'"));
    }
}
