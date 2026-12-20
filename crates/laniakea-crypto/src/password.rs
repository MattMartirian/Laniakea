//! Argon2id password hashing for keyslots (Q-03, INV-S4).
//!
//! Parameters are stored in the zone header next to the salt, so a zone
//! keeps opening with the parameters it was created with, on any machine
//! that has enough memory. Parameters below the floor are refused when
//! creating a slot, and parameters above the ceiling are refused when
//! reading a header (so a forged header cannot make the service allocate
//! terabytes or loop for hours).

use std::time::{Duration, Instant};

use argon2::{Algorithm, Argon2, Block, Params, Version};
use zeroize::{Zeroize, Zeroizing};

use crate::keys::{KEY_LEN, SecretKey};
use crate::{Error, Result};

pub const SALT_LEN: usize = 16;

/// Argon2id cost parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KdfParams {
    /// Memory in KiB.
    pub m_kib: u32,
    /// Passes over memory.
    pub t: u32,
    /// Lanes.
    pub p: u32,
}

impl KdfParams {
    /// Absolute floor for new slots: 64 MiB, 3 passes, 1 lane. This is the
    /// "memory-constrained" option of RFC 9106 section 4 and above OWASP's
    /// 2024 minimum (19 MiB, t=2). Calibration never goes below it.
    pub const MIN: KdfParams = KdfParams { m_kib: 64 * 1024, t: 3, p: 1 };

    /// Ceiling accepted when reading a header: 4 GiB, 64 passes, 16 lanes.
    pub const MAX: KdfParams = KdfParams { m_kib: 4 * 1024 * 1024, t: 64, p: 16 };

    /// Default memory used by calibration on a normal desktop: 256 MiB.
    pub const DEFAULT_M_KIB: u32 = 256 * 1024;

    /// Default lanes: 4 (the reference machine has 4 cores).
    pub const DEFAULT_P: u32 = 4;

    /// Check against the ceiling (any header we read) and the floor
    /// (`for_new_slot`).
    pub fn validate(&self, for_new_slot: bool) -> Result<()> {
        if self.m_kib > Self::MAX.m_kib || self.t > Self::MAX.t || self.p > Self::MAX.p {
            return Err(Error::KdfParams("above the accepted maximum"));
        }
        if self.p == 0 || self.t == 0 || self.m_kib < 8 * self.p {
            return Err(Error::KdfParams("invalid"));
        }
        if for_new_slot && (self.m_kib < Self::MIN.m_kib || self.t < Self::MIN.t) {
            return Err(Error::KdfParams("below the minimum"));
        }
        Ok(())
    }

    fn argon2(&self) -> Result<Argon2<'static>> {
        let params =
            Params::new(self.m_kib, self.t, self.p, Some(KEY_LEN)).map_err(|_| Error::KdfParams("rejected by argon2"))?;
        Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
    }
}

/// Derive a 256-bit key from a password with Argon2id v1.3.
///
/// Memory is allocated fallibly (an unaffordable setting returns
/// [`Error::OutOfMemory`] instead of aborting the service) and is zeroed
/// before it is freed, since it holds password-derived data.
pub fn derive_key(password: &[u8], salt: &[u8; SALT_LEN], params: &KdfParams) -> Result<SecretKey> {
    params.validate(false)?;
    let argon = params.argon2()?;
    let blocks_len = argon.params().block_count();
    let mut memory: Vec<Block> = Vec::new();
    memory.try_reserve_exact(blocks_len).map_err(|_| Error::OutOfMemory)?;
    memory.resize(blocks_len, Block::default());
    let mut out = Zeroizing::new([0u8; KEY_LEN]);
    let result = argon.hash_password_into_with_memory(password, salt, &mut *out, &mut memory[..]);
    memory.zeroize();
    result.map_err(|_| Error::KdfParams("argon2 failed"))?;
    Ok(SecretKey::from_bytes(*out))
}

/// Generate a random salt.
pub fn new_salt() -> [u8; SALT_LEN] {
    let mut s = [0u8; SALT_LEN];
    crate::random_bytes(&mut s);
    s
}

/// Result of [`calibrate`].
#[derive(Debug, Clone, Copy)]
pub struct Calibration {
    pub params: KdfParams,
    pub measured: Duration,
}

/// Pick the number of passes so that one derivation takes about `target`
/// on this machine, at the given memory and lanes. Never returns
/// parameters below [`KdfParams::MIN`]. If even the minimum takes longer
/// than the target, the minimum is returned with its real time.
pub fn calibrate(target: Duration, m_kib: u32, p: u32) -> Result<Calibration> {
    let m_kib = m_kib.max(KdfParams::MIN.m_kib);
    let salt = [0u8; SALT_LEN];
    let time = |params: &KdfParams| -> Result<Duration> {
        let start = Instant::now();
        derive_key(b"calibration", &salt, params)?;
        Ok(start.elapsed())
    };
    // Time is close to linear in t; measure one pass and scale.
    let one = KdfParams { m_kib, t: 1, p };
    time(&one)?; // warm-up (page faults, thread pool)
    let per_pass = time(&one)?;
    let estimate = (target.as_secs_f64() / per_pass.as_secs_f64()).round() as u32;
    let mut params = KdfParams { m_kib, t: estimate.clamp(KdfParams::MIN.t, KdfParams::MAX.t), p };
    let mut measured = time(&params)?;
    // One correction step in each direction is enough in practice.
    if measured > target.mul_f64(1.25) && params.t > KdfParams::MIN.t {
        params.t -= 1;
        measured = time(&params)?;
    } else if measured < target.mul_f64(0.8) && params.t < KdfParams::MAX.t {
        params.t += 1;
        measured = time(&params)?;
    }
    Ok(Calibration { params, measured })
}
