//! The guardian as a real process, against the crypto crate used directly.

use std::path::PathBuf;
use std::time::Duration;

use laniakea_crypto::container::{Params, SealedPart, Shape, StreamKind, decrypt_from_slice};
use laniakea_crypto::keys::{self, SubkeyPurpose, WRAPPED_LEN, WrapPurpose, WrappedKey};
use laniakea_crypto::password::KdfParams;
use laniakea_crypto::zone::{NewZone, ZoneHeader};
use laniakea_guardian::client::{ClientError, GuardianClient};
use laniakea_guardian::{Failure, Stream};

fn program() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_laniakea-guardian"))
}

fn client() -> GuardianClient {
    GuardianClient::new(&program(), Duration::from_secs(120))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn zone(password: &[u8]) -> NewZone {
    ZoneHeader::create(password, KdfParams::MIN).unwrap()
}

#[test]
fn a_wrong_password_unlocks_nothing_and_the_right_one_does() {
    let new = zone(b"correct horse");
    let guardian = client();
    let header = new.header.encode();
    assert_eq!(guardian.unlock(&header, b"wrong"), Err(ClientError::Refused(Failure::WrongPassword)));
    // Nothing is open after a failed try.
    assert_eq!(guardian.index_key(&hex(&new.header.zone_id)).unwrap_err(), ClientError::Refused(Failure::Locked));
    assert_eq!(guardian.unlock(&header, b"correct horse").unwrap(), hex(&new.header.zone_id));
    assert!(guardian.index_key(&hex(&new.header.zone_id)).is_ok());
}

#[test]
fn what_the_guardian_seals_opens_with_the_crypto_crate_and_back() {
    let new = zone(b"pw");
    let (zone_id, file_id) = (hex(&new.header.zone_id), [7u8; 16]);
    let file = hex(&file_id);
    let guardian = client();
    guardian.unlock(&new.header.encode(), b"pw").unwrap();

    let wrapped = guardian.new_file_key(&zone_id, &file).unwrap();
    assert_eq!(wrapped.len(), WRAPPED_LEN);
    let plaintext = b"a private picture, more or less".repeat(5000);
    let container = guardian.seal(&zone_id, &file, Stream::Content, &wrapped, &plaintext).unwrap();
    assert_ne!(container[..64], plaintext[..64]);
    assert_eq!(guardian.open(&zone_id, &file, Stream::Content, &wrapped, &container).unwrap(), plaintext);

    // The same bytes open outside the guardian with the keys the test holds.
    let mut context = new.header.zone_id.to_vec();
    context.extend_from_slice(&file_id);
    let file_key = keys::unwrap(&new.zone_key, WrapPurpose::FileKey, &context, &WrappedKey(wrapped.clone().try_into().unwrap())).unwrap();
    assert_eq!(decrypt_from_slice(&file_key, &file_id, StreamKind::Content, &container).unwrap(), plaintext);

    // The index key is the one the crypto crate derives.
    let index = guardian.index_key(&zone_id).unwrap();
    assert_eq!(index.as_slice(), new.zone_key.derive(SubkeyPurpose::IndexDb, &new.header.zone_id).expose());
}

#[test]
fn keys_do_not_open_what_they_were_not_made_for() {
    let new = zone(b"pw");
    let zone_id = hex(&new.header.zone_id);
    let guardian = client();
    guardian.unlock(&new.header.encode(), b"pw").unwrap();
    let (a, b) = (hex(&[1u8; 16]), hex(&[2u8; 16]));
    let key_a = guardian.new_file_key(&zone_id, &a).unwrap();
    let sealed = guardian.seal(&zone_id, &a, Stream::Content, &key_a, b"secret").unwrap();

    // Another file's id, another stream, a modified byte, a key made for another file.
    let key_b = guardian.new_file_key(&zone_id, &b).unwrap();
    let corrupt = Err(ClientError::Refused(Failure::Corrupt));
    assert_eq!(guardian.open(&zone_id, &b, Stream::Content, &key_a, &sealed), corrupt);
    assert_eq!(guardian.open(&zone_id, &a, Stream::Content, &key_b, &sealed), corrupt);
    assert_eq!(guardian.open(&zone_id, &a, Stream::Thumbnail, &key_a, &sealed), corrupt);
    let mut flipped = sealed.clone();
    *flipped.last_mut().unwrap() ^= 1;
    assert_eq!(guardian.open(&zone_id, &a, Stream::Content, &key_a, &flipped), corrupt);
    assert_eq!(guardian.open(&zone_id, &a, Stream::Content, &key_a, &sealed).unwrap(), b"secret");
    // Garbage that is not even shaped like a key is a bad request, not a crash.
    assert_eq!(guardian.open(&zone_id, &a, Stream::Content, &[1, 2, 3], &sealed), Err(ClientError::Refused(Failure::BadRequest)));
}

#[test]
fn locking_forgets_the_key_for_one_zone_or_all() {
    let (one, two) = (zone(b"one"), zone(b"two"));
    let (id_one, id_two) = (hex(&one.header.zone_id), hex(&two.header.zone_id));
    let guardian = client();
    guardian.unlock(&one.header.encode(), b"one").unwrap();
    guardian.unlock(&two.header.encode(), b"two").unwrap();
    guardian.lock(&id_one).unwrap();
    assert_eq!(guardian.new_file_key(&id_one, &hex(&[3u8; 16])), Err(ClientError::Refused(Failure::Locked)));
    assert!(guardian.new_file_key(&id_two, &hex(&[3u8; 16])).is_ok());
    guardian.lock_all().unwrap();
    assert_eq!(guardian.new_file_key(&id_two, &hex(&[3u8; 16])), Err(ClientError::Refused(Failure::Locked)));
}

#[test]
fn a_guardian_that_answers_too_late_is_killed_and_forgets_every_key() {
    let new = zone(b"pw");
    let zone_id = hex(&new.header.zone_id);
    // Unlocking takes longer than this deadline, so the guardian is killed mid-request.
    let guardian = GuardianClient::new(&program(), Duration::from_millis(5));
    assert_eq!(guardian.unlock(&new.header.encode(), b"pw"), Err(ClientError::Timeout));
    // The next request starts a new guardian, which knows nothing.
    let patient = GuardianClient::new(&program(), Duration::from_secs(120));
    assert_eq!(patient.index_key(&zone_id), Err(ClientError::Refused(Failure::Locked)));
}

#[test]
fn a_missing_guardian_is_unavailable_not_a_panic() {
    let guardian = GuardianClient::new(&PathBuf::from("no-such-guardian-program"), Duration::from_secs(2));
    assert_eq!(guardian.lock_all(), Err(ClientError::Unavailable));
}

/// Hostile input straight into the process: it stops instead of guessing.
#[test]
fn a_hostile_frame_stops_the_process() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut child = Command::new(program()).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
    // A header length of 4 GiB, far past the cap.
    child.stdin.take().unwrap().write_all(&u32::MAX.to_le_bytes()).unwrap();
    let status = child.wait().unwrap();
    assert!(!status.success());
}

const FLOOR: laniakea_guardian::Kdf = laniakea_guardian::Kdf { m_kib: KdfParams::MIN.m_kib, t: KdfParams::MIN.t, p: KdfParams::MIN.p };

#[test]
fn the_master_password_opens_the_master_key_inside_the_guardian() {
    let guardian = client();
    let header = guardian.create_master(b"a", FLOOR).unwrap();
    // The reply is a header the crypto crate can open with the same password, and nothing else.
    let parsed = laniakea_crypto::master::MasterHeader::decode(&header).unwrap();
    assert!(parsed.unlock(b"a").is_ok());

    let other = client();
    assert_eq!(other.unlock_master(&header, b"b"), Err(ClientError::Refused(Failure::WrongPassword)));
    assert_eq!(other.unlock_master(&header, b"a").unwrap(), hex(&parsed.master_id));
}

#[test]
fn a_master_below_the_cost_floor_or_a_damaged_header_is_refused() {
    let guardian = client();
    let cheap = laniakea_guardian::Kdf { m_kib: 1024, t: 1, p: 1 };
    assert_eq!(guardian.create_master(b"pw", cheap), Err(ClientError::Refused(Failure::BadRequest)));
    assert_eq!(guardian.unlock_master(b"garbage", b"pw"), Err(ClientError::Refused(Failure::BadRequest)));
}

#[test]
fn a_zone_made_with_the_master_opens_with_the_master_and_not_with_a_password_it_does_not_have() {
    let guardian = client();
    let master_header = guardian.create_master(b"master", FLOOR).unwrap();
    let (zone, header) = guardian.create_zone(None).unwrap();
    // Made unlocked, so it can be used right away.
    assert!(guardian.index_key(&zone).is_ok());

    guardian.lock_all().unwrap();
    assert_eq!(guardian.unlock_with_master(&header), Err(ClientError::Refused(Failure::Locked)));
    assert_eq!(guardian.unlock(&header, b"master"), Err(ClientError::Refused(Failure::WrongPassword)));

    guardian.unlock_master(&master_header, b"master").unwrap();
    assert_eq!(guardian.unlock_with_master(&header).unwrap(), zone);
    assert!(guardian.index_key(&zone).is_ok());
}

#[test]
fn a_zone_with_its_own_password_opens_with_it_alone_or_with_the_master() {
    let guardian = client();
    let master_header = guardian.create_master(b"master", FLOOR).unwrap();
    let (zone, header) = guardian.create_zone(Some((b"own", FLOOR))).unwrap();
    guardian.lock_all().unwrap();

    // The own password needs no master at all.
    assert_eq!(guardian.unlock(&header, b"own").unwrap(), zone);
    assert_eq!(guardian.unlock(&header, b"master"), Err(ClientError::Refused(Failure::WrongPassword)));
    guardian.lock_all().unwrap();
    guardian.unlock_master(&master_header, b"master").unwrap();
    assert_eq!(guardian.unlock_with_master(&header).unwrap(), zone);
}

#[test]
fn a_zone_cannot_be_made_without_the_master_and_locking_everything_forgets_it() {
    let guardian = client();
    assert_eq!(guardian.create_zone(None), Err(ClientError::Refused(Failure::Locked)));
    guardian.create_master(b"m", FLOOR).unwrap();
    assert!(guardian.create_zone(None).is_ok());
    guardian.lock_all().unwrap();
    assert_eq!(guardian.create_zone(None), Err(ClientError::Refused(Failure::Locked)));
}

#[test]
fn locking_the_master_keeps_open_zones_open_and_stops_new_zones_from_opening() {
    let guardian = client();
    let master_header = guardian.create_master(b"m", FLOOR).unwrap();
    let (zone, header) = guardian.create_zone(None).unwrap();
    guardian.lock_master().unwrap();
    assert!(guardian.index_key(&zone).is_ok(), "the zone stays open");
    assert_eq!(guardian.create_zone(None), Err(ClientError::Refused(Failure::Locked)));
    guardian.lock(&zone).unwrap();
    assert_eq!(guardian.unlock_with_master(&header), Err(ClientError::Refused(Failure::Locked)));
    // Opening it again needs the master password again.
    guardian.unlock_master(&master_header, b"m").unwrap();
    assert_eq!(guardian.unlock_with_master(&header).unwrap(), zone);
}

#[test]
fn changing_the_master_password_checks_the_old_one_and_leaves_every_zone_as_it_was() {
    let guardian = client();
    let old_header = guardian.create_master(b"old master", FLOOR).unwrap();
    let (_, zone_header) = guardian.create_zone(None).unwrap();
    guardian.lock_all().unwrap();

    assert_eq!(guardian.change_master_password(&old_header, b"not it", b"new", FLOOR), Err(ClientError::Refused(Failure::WrongPassword)));
    let new_header = guardian.change_master_password(&old_header, b"old master", b"new", FLOOR).unwrap();
    // The old password no longer opens the master; the new one opens the same zone, which was not touched.
    assert_eq!(guardian.unlock_master(&new_header, b"old master"), Err(ClientError::Refused(Failure::WrongPassword)));
    guardian.unlock_master(&new_header, b"new").unwrap();
    assert!(guardian.unlock_with_master(&zone_header).is_ok());
}

#[test]
fn a_zone_gets_its_own_password_keeps_the_master_and_can_give_it_up() {
    let guardian = client();
    let master = guardian.create_master(b"m", FLOOR).unwrap();
    let (_, plain) = guardian.create_zone(None).unwrap();
    guardian.lock_all().unwrap();

    // Without its own password the zone is changed by proving the master password.
    assert_eq!(guardian.change_zone_password(&plain, Some(&master), b"wrong", b"own", Some(FLOOR)), Err(ClientError::Refused(Failure::WrongPassword)));
    assert_eq!(guardian.change_zone_password(&plain, None, b"m", b"own", Some(FLOOR)), Err(ClientError::Refused(Failure::WrongPassword)));
    let with_own = guardian.change_zone_password(&plain, Some(&master), b"m", b"own", Some(FLOOR)).unwrap();
    assert!(guardian.unlock(&with_own, b"own").is_ok());
    guardian.unlock_master(&master, b"m").unwrap();
    assert!(guardian.unlock_with_master(&with_own).is_ok(), "the master still opens it");

    // Changing it again takes the current one; clearing leaves only the master.
    let changed = guardian.change_zone_password(&with_own, None, b"own", b"other", Some(FLOOR)).unwrap();
    assert_eq!(guardian.unlock(&changed, b"own"), Err(ClientError::Refused(Failure::WrongPassword)));
    assert!(guardian.unlock(&changed, b"other").is_ok());
    let cleared = guardian.change_zone_password(&changed, None, b"other", b"", None).unwrap();
    assert_eq!(guardian.unlock(&cleared, b"other"), Err(ClientError::Refused(Failure::WrongPassword)));
    assert!(guardian.unlock_with_master(&cleared).is_ok());
}

#[test]
fn a_file_sealed_in_pieces_is_the_same_kind_of_container_and_its_blocks_open_alone() {
    let new = zone(b"pw");
    let (zone_id, file) = (hex(&new.header.zone_id), hex(&[7u8; 16]));
    let guardian = client();
    guardian.unlock(&new.header.encode(), b"pw").unwrap();
    let key = guardian.new_file_key(&zone_id, &file).unwrap();
    let plain: Vec<u8> = (0..3_000_000u32).map(|n| (n % 251) as u8).collect();
    let mut sealing = guardian.begin_seal(&zone_id, &file, &key).unwrap();
    let mut container = Vec::new();
    for piece in plain.chunks(700_001) {
        container.extend(sealing.write(piece).unwrap());
    }
    container.extend(sealing.finish().unwrap());
    assert_eq!(guardian.open(&zone_id, &file, Stream::Content, &key, &container).unwrap(), plain);

    let shape = Shape::new(Params::DEFAULT, container.len() as u64).unwrap();
    let place = shape.sealed(20..22);
    let blocks = &container[place.start as usize..place.end as usize];
    let len = container.len() as u64;
    let part = |first| SealedPart { header: &container[..48], container_len: len, first, blocks };
    assert_eq!(guardian.open_blocks(&zone_id, &file, &key, part(20)).unwrap(), plain[20 * 65_536..22 * 65_536]);
    assert_eq!(guardian.open_blocks(&zone_id, &file, &key, part(21)), Err(ClientError::Refused(Failure::Corrupt)));
}

#[test]
fn locking_the_zone_ends_a_file_that_was_being_sealed() {
    let new = zone(b"pw");
    let (zone_id, file) = (hex(&new.header.zone_id), hex(&[7u8; 16]));
    let guardian = client();
    guardian.unlock(&new.header.encode(), b"pw").unwrap();
    let key = guardian.new_file_key(&zone_id, &file).unwrap();
    let mut sealing = guardian.begin_seal(&zone_id, &file, &key).unwrap();
    sealing.write(b"half").unwrap();
    guardian.lock(&zone_id).unwrap();
    // Unlocking again does not bring it back.
    guardian.unlock(&new.header.encode(), b"pw").unwrap();
    assert_eq!(sealing.write(b"the rest"), Err(ClientError::Refused(Failure::Locked)));
}

#[test]
fn a_file_changes_zone_by_wrapping_its_key_again_and_only_with_both_open() {
    let guardian = client();
    let (from, to) = (zone(b"one"), zone(b"two"));
    let (from, to_id) = (guardian.unlock(&from.header.encode(), b"one").unwrap(), hex(&to.header.zone_id));
    let file = hex(&keys::new_id());
    let key = guardian.new_file_key(&from, &file).unwrap();
    let sealed = guardian.seal(&from, &file, Stream::Content, &key, b"the same file").unwrap();
    assert!(matches!(guardian.rewrap(&from, &to_id, &file, &key), Err(ClientError::Refused(Failure::Locked))));
    guardian.unlock(&to.header.encode(), b"two").unwrap();
    let moved = guardian.rewrap(&from, &to_id, &file, &key).unwrap();
    assert_eq!(guardian.open(&to_id, &file, Stream::Content, &moved, &sealed).unwrap(), b"the same file");
    // Each wrapped key is only good in its own zone.
    assert!(guardian.open(&from, &file, Stream::Content, &moved, &sealed).is_err());
    assert!(guardian.open(&to_id, &file, Stream::Content, &key, &sealed).is_err());
}

/// That its memory is locked is tested where it is made (`memory.rs`); this is that the program uses it.
#[cfg(target_os = "linux")]
#[test]
fn the_process_keeps_its_memory_locked() {
    let guardian = client();
    guardian.unlock(&zone(b"pw").header.encode(), b"pw").unwrap();
    let ours = format!("PPid:\t{}\n", std::process::id());
    let locked = |status: &String| status.lines().any(|line| line.starts_with("VmLck:") && !line.ends_with(" 0 kB"));
    let mut processes = std::fs::read_dir("/proc").unwrap().filter_map(|entry| std::fs::read_to_string(entry.ok()?.path().join("status")).ok());
    assert!(processes.any(|status| status.contains(&ours) && locked(&status)));
}
