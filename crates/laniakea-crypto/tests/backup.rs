//! The backup file: opens whole with its password, and not at all otherwise.

use std::io::{Cursor, Read, Write};

use laniakea_crypto::Error;
use laniakea_crypto::backup::{self, BackupHeader, HEADER_LEN};
use laniakea_crypto::password::KdfParams;

fn sample(content: &[u8]) -> Vec<u8> {
    let (header, key) = BackupHeader::create(b"master", KdfParams::MIN).unwrap();
    let mut writer = backup::write(Vec::new(), &header, &key).unwrap();
    writer.write_all(content).unwrap();
    writer.finish().unwrap()
}

fn open(file: &[u8], password: &[u8]) -> Result<Vec<u8>, Error> {
    let mut input = Cursor::new(file);
    let header = backup::read_header(&mut input)?;
    let key = header.unlock(password)?;
    let mut out = Vec::new();
    backup::read(input, &header, &key)?.read_to_end(&mut out)?;
    Ok(out)
}

#[test]
fn what_goes_in_comes_out_with_the_password_and_nothing_does_without_it() {
    for len in [0, 1, 64 * 1024, 200_000] {
        let content: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
        let file = sample(&content);
        assert_eq!(open(&file, b"master").unwrap(), content);
        assert_eq!(open(&file, b"Master").unwrap_err(), Error::Authentication);
    }
}

#[test]
fn the_content_cannot_be_read_in_the_file() {
    let file = sample(b"canary-file-name.png");
    assert!(!file.windows(6).any(|w| w == b"canary"));
}

#[test]
fn a_changed_byte_or_a_cut_anywhere_is_noticed() {
    let file = sample(&vec![7u8; 150_000]);
    // One Argon2id run per case is slow, so a spread of places: each header field, the container header, every block.
    for at in [7, 22, 36, 60, HEADER_LEN + 10, HEADER_LEN + 60, HEADER_LEN + 70_000, file.len() - 1] {
        let mut bad = file.clone();
        bad[at] ^= 1;
        assert!(open(&bad, b"master").is_err(), "byte {at}");
    }
    let block = 64 * 1024 + 16;
    for len in [0, 10, HEADER_LEN, HEADER_LEN + 48, HEADER_LEN + 48 + block, HEADER_LEN + 48 + 2 * block, file.len() - 1] {
        assert!(open(&file[..len], b"master").is_err(), "cut at {len}");
    }
}

#[test]
fn other_files_newer_versions_and_absurd_costs_are_refused_before_any_work() {
    let file = sample(b"x");
    let mut other = file.clone();
    other[0] = b'X';
    assert!(matches!(open(&other, b"master"), Err(Error::Format(_))));
    let mut newer = file.clone();
    newer[4] = 9;
    assert_eq!(open(&newer, b"master").unwrap_err(), Error::UnsupportedVersion(9));
    let mut absurd = file;
    absurd[22..26].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(open(&absurd, b"master"), Err(Error::KdfParams(_))));
}
