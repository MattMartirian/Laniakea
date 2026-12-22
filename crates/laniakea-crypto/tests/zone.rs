//! Zone header and keyslot tests (GDD 11: "Contraseña incorrecta",
//! "Recuperación", "Manipulación"). They use the real Argon2id floor
//! (64 MiB, t=3), so dependencies are optimized even in test builds.

use laniakea_crypto::Error;
use laniakea_crypto::keys::{SecretKey, SubkeyPurpose};
use laniakea_crypto::password::KdfParams;
use laniakea_crypto::zone::{Keyslot, ZoneHeader};

/// The floor (64 MiB, t=3). Slow-ish in debug builds but it's the real thing.
const P: KdfParams = KdfParams::MIN;

#[test]
fn create_unlock_and_wrong_password() {
    let z = ZoneHeader::create(b"correct horse battery staple", P).unwrap();
    let encoded = z.header.encode();
    let header = ZoneHeader::decode(&encoded).unwrap();
    assert_eq!(header, z.header);
    assert_eq!(
        header
            .unlock_with_password(b"correct horse battery staple")
            .unwrap(),
        z.zone_key
    );
    assert_eq!(
        header.unlock_with_password(b"correct horse battery stapl"),
        Err(Error::Authentication)
    );
    assert_eq!(header.unlock_with_password(b""), Err(Error::Authentication));
    assert_eq!(
        header.unlock_with_recovery(&z.recovery_key).unwrap(),
        z.zone_key
    );
    assert_eq!(
        header.unlock_with_recovery(&SecretKey::generate()),
        Err(Error::Authentication)
    );
}

#[test]
fn recovery_then_new_password_keeps_zone_key() {
    // Forgot the password, have the recovery key: set a new password. The
    // zone key (and so every file) is unchanged (INV-D6).
    let z = ZoneHeader::create(b"old password", P).unwrap();
    let mut header = z.header.clone();
    let zone_key = header.unlock_with_recovery(&z.recovery_key).unwrap();
    header.set_password(&zone_key, b"new password", P).unwrap();
    let header = ZoneHeader::decode(&header.encode()).unwrap();
    assert_eq!(
        header.unlock_with_password(b"new password").unwrap(),
        z.zone_key
    );
    assert_eq!(
        header.unlock_with_password(b"old password"),
        Err(Error::Authentication)
    );
    // Lost the recovery key but have the password: regenerate it.
    let mut header = header;
    let new_recovery = header.regenerate_recovery(&zone_key);
    assert_eq!(
        header.unlock_with_recovery(&new_recovery).unwrap(),
        z.zone_key
    );
    assert_eq!(
        header.unlock_with_recovery(&z.recovery_key),
        Err(Error::Authentication)
    );
}

#[test]
fn tampered_header_never_unlocks() {
    let z = ZoneHeader::create(b"pw", P).unwrap();
    let encoded = z.header.encode();
    // Flip each byte after the magic and version. The result must either be
    // rejected as malformed or fail to unlock; it must never unlock.
    // Every byte of the zone id, password params and salt, then a sample of
    // the wrapped keys (each case costs one or two Argon2id runs).
    let positions =
        (6..6 + 16 + 1 + 1 + 12 + 16).chain((6 + 16 + 1 + 1 + 12 + 16..encoded.len()).step_by(5));
    for pos in positions {
        let mut bad = encoded.clone();
        bad[pos] ^= 0x01;
        let Ok(h) = ZoneHeader::decode(&bad) else {
            continue;
        };
        let pw = h.unlock_with_password(b"pw");
        let rec = h.unlock_with_recovery(&z.recovery_key);
        assert!(
            pw.is_err() || rec.is_err(),
            "byte {pos}: tampered header still fully unlocks"
        );
        // Changing the zone id, the params or the salt must break the
        // password slot; changing the recovery slot must break recovery.
        if pos < 6 + 16 + 1 + 1 + 12 + 16 {
            assert!(pw.is_err(), "byte {pos}: password slot not bound");
        }
    }
}

#[test]
fn absurd_params_are_rejected_before_any_work() {
    let z = ZoneHeader::create(b"pw", P).unwrap();
    let mut bad = z.header.clone();
    if let Keyslot::Password { params, .. } = &mut bad.slots[0] {
        params.m_kib = u32::MAX; // 4 TiB
    }
    assert!(matches!(
        ZoneHeader::decode(&bad.encode()),
        Err(Error::KdfParams(_))
    ));
}

#[test]
fn floor_is_enforced_for_new_slots() {
    let weak = KdfParams {
        m_kib: 19 * 1024,
        t: 2,
        p: 1,
    };
    assert!(matches!(
        ZoneHeader::create(b"pw", weak),
        Err(Error::KdfParams(_))
    ));
}

#[test]
fn index_key_is_stable_and_separated() {
    let z = ZoneHeader::create(b"pw", P).unwrap();
    let a = z.zone_key.derive(SubkeyPurpose::IndexDb, &z.header.zone_id);
    let b = z.zone_key.derive(SubkeyPurpose::IndexDb, &z.header.zone_id);
    let c = z
        .zone_key
        .derive(SubkeyPurpose::ContentHash, &z.header.zone_id);
    assert_eq!(a, b);
    assert_ne!(a, c);
}

#[test]
fn the_master_key_opens_a_zone_that_has_no_password_of_its_own() {
    let master = SecretKey::generate();
    let (header, zone_key) = ZoneHeader::create_with_master(&master, None).unwrap();
    let header = ZoneHeader::decode(&header.encode()).unwrap();
    assert_eq!(header.password_params(), None);
    assert_eq!(header.unlock_with_master(&master).unwrap(), zone_key);
    assert_eq!(header.unlock_with_master(&SecretKey::generate()), Err(Error::Authentication));
    assert_eq!(header.unlock_with_password(b"anything"), Err(Error::Authentication));
}

#[test]
fn a_zone_with_its_own_password_opens_with_either() {
    let master = SecretKey::generate();
    let (header, zone_key) = ZoneHeader::create_with_master(&master, Some((b"own", P))).unwrap();
    assert_eq!(header.unlock_with_password(b"own").unwrap(), zone_key);
    assert_eq!(header.unlock_with_master(&master).unwrap(), zone_key);
    assert_eq!(header.unlock_with_password(b"owm"), Err(Error::Authentication));
}

#[test]
fn a_master_slot_does_not_open_another_zone_and_resists_edits() {
    let master = SecretKey::generate();
    let (a, _) = ZoneHeader::create_with_master(&master, None).unwrap();
    let (mut b, _) = ZoneHeader::create_with_master(&master, None).unwrap();
    // Move zone a's slot into zone b: bound to the zone id, so it must not open.
    b.slots = a.slots.clone();
    assert_eq!(b.unlock_with_master(&master), Err(Error::Authentication));
    // A flipped byte in the stored header makes the slot fail, not open something else.
    let mut bytes = a.encode();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    let damaged = ZoneHeader::decode(&bytes).unwrap();
    assert_eq!(damaged.unlock_with_master(&master), Err(Error::Authentication));
}

#[test]
fn the_slot_survives_a_new_password_and_a_new_master_replaces_it() {
    let master = SecretKey::generate();
    let (mut header, zone_key) = ZoneHeader::create_with_master(&master, None).unwrap();
    header.set_password(&zone_key, b"later", P).unwrap();
    assert_eq!(header.unlock_with_master(&master).unwrap(), zone_key);
    let other = SecretKey::generate();
    header.set_master(&zone_key, &other);
    assert_eq!(header.unlock_with_master(&master), Err(Error::Authentication));
    assert_eq!(header.unlock_with_master(&other).unwrap(), zone_key);
    assert_eq!(header.slots.iter().filter(|s| matches!(s, Keyslot::Master { .. })).count(), 1);
}
