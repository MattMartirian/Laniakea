//! The master header (`master.hdr`, GDD 5.3).
//!
//! The user chooses a master password. It never opens files directly: Argon2id turns it into a
//! key-encryption key that wraps the **master key M**, an internal random 32-byte key. M is stored only in
//! that wrapped form, so without the user's password nobody has it. Each zone header keeps a slot with its
//! zone key wrapped by M (`zone::Keyslot::Master`), which is how one password opens every zone that has no
//! password of its own. Changing the master password rewraps M and nothing else (INV-D6).
//!
//! ```text
//! "LNKM" | version u16 | master_id [16] | slot_count u8 | slots...
//! password slot: 0x01 | m_kib u32 | t u32 | p u32 | salt [16] | wrapped [72]
//! ```
//!
//! Only a password slot exists today; the count byte and slot types leave room for a recovery slot.

use crate::keys::{self, ID_LEN, Id, SecretKey, WRAPPED_LEN, WrapPurpose, WrappedKey};
use crate::password::{self, KdfParams, SALT_LEN};
use crate::{Error, FORMAT_VERSION, Result};

pub const MAGIC: [u8; 4] = *b"LNKM";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MasterHeader {
    pub master_id: Id,
    params: KdfParams,
    salt: [u8; SALT_LEN],
    wrapped: WrappedKey,
}

fn context(master_id: &Id, params: &KdfParams, salt: &[u8; SALT_LEN]) -> Vec<u8> {
    let mut c = Vec::with_capacity(ID_LEN + 1 + 12 + SALT_LEN);
    c.extend_from_slice(master_id);
    c.push(1);
    c.extend_from_slice(&params.m_kib.to_le_bytes());
    c.extend_from_slice(&params.t.to_le_bytes());
    c.extend_from_slice(&params.p.to_le_bytes());
    c.extend_from_slice(salt);
    c
}

impl MasterHeader {
    /// Makes a fresh master key and wraps it under `password`. Returns the header and the key.
    pub fn create(password: &[u8], params: KdfParams) -> Result<(Self, SecretKey)> {
        let master_key = SecretKey::generate();
        let header = Self::wrap_under(keys::new_id(), &master_key, password, params)?;
        Ok((header, master_key))
    }

    fn wrap_under(master_id: Id, master_key: &SecretKey, password: &[u8], params: KdfParams) -> Result<Self> {
        params.validate(true)?;
        let salt = password::new_salt();
        let kek = password::derive_key(password, &salt, &params)?;
        let wrapped = keys::wrap(&kek, WrapPurpose::PasswordSlot, &context(&master_id, &params, &salt), master_key);
        Ok(Self { master_id, params, salt, wrapped })
    }

    /// Opens the master key with the password. A wrong password and a damaged header give the same error.
    pub fn unlock(&self, password: &[u8]) -> Result<SecretKey> {
        let kek = password::derive_key(password, &self.salt, &self.params)?;
        keys::unwrap(&kek, WrapPurpose::PasswordSlot, &context(&self.master_id, &self.params, &self.salt), &self.wrapped)
            .map_err(|_| Error::Authentication)
    }

    /// Changes the master password: a new salt, the same master key, so no zone is touched.
    pub fn change_password(&mut self, master_key: &SecretKey, password: &[u8], params: KdfParams) -> Result<()> {
        *self = Self::wrap_under(self.master_id, master_key, password, params)?;
        Ok(())
    }

    pub fn params(&self) -> KdfParams {
        self.params
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(4 + 2 + ID_LEN + 2 + 12 + SALT_LEN + WRAPPED_LEN);
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        out.extend_from_slice(&self.master_id);
        out.push(1);
        out.push(1);
        out.extend_from_slice(&self.params.m_kib.to_le_bytes());
        out.extend_from_slice(&self.params.t.to_le_bytes());
        out.extend_from_slice(&self.params.p.to_le_bytes());
        out.extend_from_slice(&self.salt);
        out.extend_from_slice(&self.wrapped.0);
        out
    }

    /// Parses a header. Rejects KDF parameters above the maximum before any work is done.
    pub fn decode(data: &[u8]) -> Result<Self> {
        let mut r = data;
        if take(&mut r, 4)? != MAGIC {
            return Err(Error::Format("not a Laniakea master header"));
        }
        let version = u16::from_le_bytes(array(&mut r)?);
        if version > FORMAT_VERSION {
            return Err(Error::UnsupportedVersion(version));
        }
        if version != FORMAT_VERSION {
            return Err(Error::Format("unknown master header version"));
        }
        let master_id: Id = array(&mut r)?;
        if take(&mut r, 1)?[0] != 1 || take(&mut r, 1)?[0] != 1 {
            return Err(Error::Format("unsupported master header slots"));
        }
        let params = KdfParams {
            m_kib: u32::from_le_bytes(array(&mut r)?),
            t: u32::from_le_bytes(array(&mut r)?),
            p: u32::from_le_bytes(array(&mut r)?),
        };
        params.validate(false)?;
        let salt = array(&mut r)?;
        let wrapped = WrappedKey(array(&mut r)?);
        if !r.is_empty() {
            return Err(Error::Format("trailing bytes"));
        }
        Ok(Self { master_id, params, salt, wrapped })
    }
}

fn take<'a>(r: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
    if r.len() < n {
        return Err(Error::Format("truncated master header"));
    }
    let (a, b) = r.split_at(n);
    *r = b;
    Ok(a)
}

fn array<const N: usize>(r: &mut &[u8]) -> Result<[u8; N]> {
    Ok(take(r, N)?.try_into().expect("length checked"))
}
