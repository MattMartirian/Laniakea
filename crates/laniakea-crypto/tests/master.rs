//! Master header tests: the user's password opens the master key, nothing else does.
//! They use the real Argon2id floor, like the zone tests.

use laniakea_crypto::Error;
use laniakea_crypto::keys::SecretKey;
use laniakea_crypto::master::MasterHeader;
use laniakea_crypto::password::KdfParams;
use laniakea_crypto::zone::ZoneHeader;

const P: KdfParams = KdfParams::MIN;

#[test]
fn the_password_opens_the_master_key_and_a_wrong_one_does_not() {
    let (header, master) = MasterHeader::create(b"master", P).unwrap();
    let header = MasterHeader::decode(&header.encode()).unwrap();
    assert_eq!(header.unlock(b"master").unwrap(), master);
    assert_eq!(header.unlock(b"Master"), Err(Error::Authentication));
    assert_eq!(header.unlock(b""), Err(Error::Authentication));
}

#[test]
fn a_one_letter_password_is_accepted() {
    let (header, master) = MasterHeader::create(b"a", P).unwrap();
    assert_eq!(header.unlock(b"a").unwrap(), master);
}

#[test]
fn the_master_key_is_never_stored_in_the_clear() {
    let (header, master) = MasterHeader::create(b"pw", P).unwrap();
    let bytes = header.encode();
    assert!(!bytes.windows(32).any(|w| w == master.expose()));
}

#[test]
fn changing_the_password_keeps_the_master_key_and_so_every_zone_open() {
    let (mut header, master) = MasterHeader::create(b"old", P).unwrap();
    let (zone, zone_key) = ZoneHeader::create_with_master(&master, None).unwrap();
    header.change_password(&master, b"new", P).unwrap();
    assert_eq!(header.unlock(b"old"), Err(Error::Authentication));
    let reopened = header.unlock(b"new").unwrap();
    assert_eq!(reopened, master);
    assert_eq!(zone.unlock_with_master(&reopened).unwrap(), zone_key);
}

#[test]
fn a_damaged_header_never_unlocks() {
    let (header, _) = MasterHeader::create(b"pw", P).unwrap();
    let bytes = header.encode();
    // Every byte after the magic and version: flipping it must fail, never open or crash.
    for i in 6..bytes.len() {
        let mut copy = bytes.clone();
        copy[i] ^= 1;
        if let Ok(h) = MasterHeader::decode(&copy) {
            assert_eq!(h.unlock(b"pw"), Err(Error::Authentication), "byte {i}");
        }
    }
}

#[test]
fn absurd_parameters_and_other_formats_are_refused_before_any_work() {
    let (header, _) = MasterHeader::create(b"pw", P).unwrap();
    let mut bytes = header.encode();
    // m_kib starts after magic 4, version 2, id 16, count 1, type 1.
    bytes[24..28].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(MasterHeader::decode(&bytes).is_err());
    let (zone, _) = ZoneHeader::create_with_master(&SecretKey::generate(), None).unwrap();
    assert!(MasterHeader::decode(&zone.encode()).is_err());
    assert!(MasterHeader::decode(&[]).is_err());
    let mut newer = header.encode();
    newer[4..6].copy_from_slice(&2u16.to_le_bytes());
    assert_eq!(MasterHeader::decode(&newer), Err(Error::UnsupportedVersion(2)));
}
