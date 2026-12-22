//! Zone header (`zone.hdr`) with independent keyslots, like LUKS (GDD 5.3).
//!
//! The zone key is random. Each keyslot wraps the same zone key under a
//! different secret: the password (through Argon2id) or the recovery key.
//! Changing the password only rewrites one slot (INV-D6).
//!
//! Binary layout (little endian):
//!
//! ```text
//! "LNKZ" | version u16 | zone_id [16] | slot_count u8 | slots...
//! password slot: 0x01 | m_kib u32 | t u32 | p u32 | salt [16] | wrapped [72]
//! recovery slot: 0x02 | wrapped [72]
//! master slot:   0x03 | wrapped [72]
//! ```
//!
//! The associated data of each wrapped zone key contains the format
//! version, the zone id, the slot type and (for password slots) the KDF
//! parameters and salt, so editing any of them makes the slot fail.

use crate::keys::{self, ID_LEN, Id, SecretKey, WRAPPED_LEN, WrapPurpose, WrappedKey};
use crate::password::{self, KdfParams, SALT_LEN};
use crate::{Error, FORMAT_VERSION, Result};

pub const MAGIC: [u8; 4] = *b"LNKZ";
const MAX_SLOTS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Keyslot {
    Password {
        params: KdfParams,
        salt: [u8; SALT_LEN],
        wrapped: WrappedKey,
    },
    Recovery {
        wrapped: WrappedKey,
    },
    /// The zone key wrapped by the master key M, so the master password opens the zone too.
    Master {
        wrapped: WrappedKey,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneHeader {
    pub zone_id: Id,
    pub slots: Vec<Keyslot>,
}

/// Everything a new zone produces. The recovery key is shown to the user
/// once (24 words, Q-04) and never stored.
pub struct NewZone {
    pub header: ZoneHeader,
    pub zone_key: SecretKey,
    pub recovery_key: SecretKey,
}

fn password_context(zone_id: &Id, params: &KdfParams, salt: &[u8; SALT_LEN]) -> Vec<u8> {
    let mut c = Vec::with_capacity(ID_LEN + 1 + 12 + SALT_LEN);
    c.extend_from_slice(zone_id);
    c.push(1);
    c.extend_from_slice(&params.m_kib.to_le_bytes());
    c.extend_from_slice(&params.t.to_le_bytes());
    c.extend_from_slice(&params.p.to_le_bytes());
    c.extend_from_slice(salt);
    c
}

fn recovery_context(zone_id: &Id) -> Vec<u8> {
    let mut c = zone_id.to_vec();
    c.push(2);
    c
}

fn master_context(zone_id: &Id) -> Vec<u8> {
    let mut c = zone_id.to_vec();
    c.push(3);
    c
}

impl ZoneHeader {
    /// Create a zone with a random key, a password slot and a recovery slot.
    pub fn create(password: &[u8], params: KdfParams) -> Result<NewZone> {
        params.validate(true)?;
        let zone_id = keys::new_id();
        let zone_key = SecretKey::generate();
        let recovery_key = SecretKey::generate();
        let mut header = ZoneHeader {
            zone_id,
            slots: Vec::new(),
        };
        header.set_password(&zone_key, password, params)?;
        header.slots.push(Keyslot::Recovery {
            wrapped: keys::wrap(
                &recovery_key,
                WrapPurpose::RecoverySlot,
                &recovery_context(&zone_id),
                &zone_key,
            ),
        });
        Ok(NewZone {
            header,
            zone_key,
            recovery_key,
        })
    }

    /// A new zone that the master key opens, with its own password only when the user gave one. It has no
    /// recovery slot: the recovery key is added separately (`regenerate_recovery`).
    pub fn create_with_master(
        master_key: &SecretKey,
        own_password: Option<(&[u8], KdfParams)>,
    ) -> Result<(ZoneHeader, SecretKey)> {
        let zone_id = keys::new_id();
        let zone_key = SecretKey::generate();
        let mut header = ZoneHeader { zone_id, slots: Vec::new() };
        header.set_master(&zone_key, master_key);
        if let Some((password, params)) = own_password {
            header.set_password(&zone_key, password, params)?;
        }
        Ok((header, zone_key))
    }

    /// Replace the master slot. Only the zone key is re-wrapped.
    pub fn set_master(&mut self, zone_key: &SecretKey, master_key: &SecretKey) {
        let wrapped = keys::wrap(master_key, WrapPurpose::MasterSlot, &master_context(&self.zone_id), zone_key);
        self.slots.retain(|s| !matches!(s, Keyslot::Master { .. }));
        self.slots.push(Keyslot::Master { wrapped });
    }

    /// Open the zone with the master key. A wrong key and a damaged slot give the same error.
    pub fn unlock_with_master(&self, master_key: &SecretKey) -> Result<SecretKey> {
        for slot in &self.slots {
            if let Keyslot::Master { wrapped } = slot
                && let Ok(k) = keys::unwrap(master_key, WrapPurpose::MasterSlot, &master_context(&self.zone_id), wrapped)
            {
                return Ok(k);
            }
        }
        Err(Error::Authentication)
    }

    /// Replace the password slot (new salt, possibly new parameters). Only
    /// the 32-byte zone key is re-wrapped; no content is re-encrypted.
    pub fn set_password(
        &mut self,
        zone_key: &SecretKey,
        password: &[u8],
        params: KdfParams,
    ) -> Result<()> {
        params.validate(true)?;
        let salt = password::new_salt();
        let kek = password::derive_key(password, &salt, &params)?;
        let wrapped = keys::wrap(
            &kek,
            WrapPurpose::PasswordSlot,
            &password_context(&self.zone_id, &params, &salt),
            zone_key,
        );
        self.slots
            .retain(|s| !matches!(s, Keyslot::Password { .. }));
        self.slots.insert(
            0,
            Keyslot::Password {
                params,
                salt,
                wrapped,
            },
        );
        Ok(())
    }

    /// Removes the zone's own password, leaving the master key (and any recovery slot) as the way in.
    /// Refused when no master slot exists, so the zone cannot be left with no way to open it.
    pub fn clear_password(&mut self) -> Result<()> {
        if !self.slots.iter().any(|s| matches!(s, Keyslot::Master { .. } | Keyslot::Recovery { .. })) {
            return Err(Error::Format("zone would have no way to open"));
        }
        self.slots.retain(|s| !matches!(s, Keyslot::Password { .. }));
        Ok(())
    }

    /// Replace the recovery slot and return the new recovery key.
    pub fn regenerate_recovery(&mut self, zone_key: &SecretKey) -> SecretKey {
        let recovery_key = SecretKey::generate();
        let wrapped = keys::wrap(
            &recovery_key,
            WrapPurpose::RecoverySlot,
            &recovery_context(&self.zone_id),
            zone_key,
        );
        self.slots
            .retain(|s| !matches!(s, Keyslot::Recovery { .. }));
        self.slots.push(Keyslot::Recovery { wrapped });
        recovery_key
    }

    /// Unlock with the password. A wrong password and a damaged slot give
    /// the same error.
    pub fn unlock_with_password(&self, password: &[u8]) -> Result<SecretKey> {
        for slot in &self.slots {
            if let Keyslot::Password {
                params,
                salt,
                wrapped,
            } = slot
            {
                let kek = password::derive_key(password, salt, params)?;
                let ctx = password_context(&self.zone_id, params, salt);
                if let Ok(k) = keys::unwrap(&kek, WrapPurpose::PasswordSlot, &ctx, wrapped) {
                    return Ok(k);
                }
            }
        }
        Err(Error::Authentication)
    }

    pub fn unlock_with_recovery(&self, recovery_key: &SecretKey) -> Result<SecretKey> {
        for slot in &self.slots {
            if let Keyslot::Recovery { wrapped } = slot
                && let Ok(k) = keys::unwrap(
                    recovery_key,
                    WrapPurpose::RecoverySlot,
                    &recovery_context(&self.zone_id),
                    wrapped,
                )
            {
                return Ok(k);
            }
        }
        Err(Error::Authentication)
    }

    /// The KDF parameters of the password slot (to offer recalibration when
    /// unlocking takes much longer or shorter than the target).
    pub fn password_params(&self) -> Option<KdfParams> {
        self.slots.iter().find_map(|s| match s {
            Keyslot::Password { params, .. } => Some(*params),
            _ => None,
        })
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(32 + self.slots.len() * 120);
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        out.extend_from_slice(&self.zone_id);
        out.push(self.slots.len() as u8);
        for slot in &self.slots {
            match slot {
                Keyslot::Password {
                    params,
                    salt,
                    wrapped,
                } => {
                    out.push(1);
                    out.extend_from_slice(&params.m_kib.to_le_bytes());
                    out.extend_from_slice(&params.t.to_le_bytes());
                    out.extend_from_slice(&params.p.to_le_bytes());
                    out.extend_from_slice(salt);
                    out.extend_from_slice(&wrapped.0);
                }
                Keyslot::Recovery { wrapped } => {
                    out.push(2);
                    out.extend_from_slice(&wrapped.0);
                }
                Keyslot::Master { wrapped } => {
                    out.push(3);
                    out.extend_from_slice(&wrapped.0);
                }
            }
        }
        out
    }

    /// Parse a header. Rejects KDF parameters above [`KdfParams::MAX`]
    /// before any work is done.
    pub fn decode(data: &[u8]) -> Result<Self> {
        let mut r = Reader(data);
        if r.take(4)? != MAGIC {
            return Err(Error::Format("not a Laniakea zone header"));
        }
        let version = u16::from_le_bytes(r.array()?);
        if version > FORMAT_VERSION {
            return Err(Error::UnsupportedVersion(version));
        }
        if version != FORMAT_VERSION {
            return Err(Error::Format("unknown zone header version"));
        }
        let zone_id: Id = r.array()?;
        let count = r.take(1)?[0] as usize;
        if count == 0 || count > MAX_SLOTS {
            return Err(Error::Format("bad slot count"));
        }
        let mut slots = Vec::with_capacity(count);
        for _ in 0..count {
            match r.take(1)?[0] {
                1 => {
                    let params = KdfParams {
                        m_kib: u32::from_le_bytes(r.array()?),
                        t: u32::from_le_bytes(r.array()?),
                        p: u32::from_le_bytes(r.array()?),
                    };
                    params.validate(false)?;
                    let salt = r.array()?;
                    let wrapped = WrappedKey(r.array()?);
                    slots.push(Keyslot::Password {
                        params,
                        salt,
                        wrapped,
                    });
                }
                2 => slots.push(Keyslot::Recovery {
                    wrapped: WrappedKey(r.array::<WRAPPED_LEN>()?),
                }),
                3 => slots.push(Keyslot::Master {
                    wrapped: WrappedKey(r.array::<WRAPPED_LEN>()?),
                }),
                _ => return Err(Error::Format("unknown slot type")),
            }
        }
        if !r.0.is_empty() {
            return Err(Error::Format("trailing bytes"));
        }
        Ok(ZoneHeader { zone_id, slots })
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.0.len() < n {
            return Err(Error::Format("truncated zone header"));
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        Ok(self.take(N)?.try_into().expect("length checked"))
    }
}
