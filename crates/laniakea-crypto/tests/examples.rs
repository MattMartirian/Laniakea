//! The examples of `docs/crypto-format-examples.json`. They were made from the description of the format alone, by a program
//! in another language and with other libraries, so opening them here shows that the document says all that is needed, and
//! that this version still reads what it says.

use std::io::{Cursor, Read};

use chacha20poly1305::{KeyInit, XChaCha20Poly1305, aead::AeadInOut};
use laniakea_crypto::backup;
use laniakea_crypto::container::{StreamKind, decrypt_from_slice};
use laniakea_crypto::keys::{Id, SecretKey, SubkeyPurpose, WrapPurpose, WrappedKey, unwrap};
use laniakea_crypto::master::MasterHeader;
use laniakea_crypto::zone::ZoneHeader;
use serde_json::Value;
use sha2::{Digest, Sha256};

fn examples() -> Value {
    serde_json::from_str(include_str!("../../../docs/crypto-format-examples.json")).unwrap()
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

fn bytes(value: &Value) -> Vec<u8> {
    let digits = text(value);
    (0..digits.len()).step_by(2).map(|at| u8::from_str_radix(&digits[at..at + 2], 16).unwrap()).collect()
}

fn id(value: &Value) -> Id {
    bytes(value).try_into().unwrap()
}

#[test]
fn the_headers_open_with_their_passwords_and_with_the_master_key() {
    let examples = examples();
    let (master, zone) = (&examples["master"], &examples["zone"]);
    let master_header = MasterHeader::decode(&bytes(&master["header"])).unwrap();
    let master_key = master_header.unlock(text(&master["password"]).as_bytes()).unwrap();
    assert_eq!(master_key.expose()[..], bytes(&master["key"]));
    assert_eq!(master_header.encode(), bytes(&master["header"]));

    let header = ZoneHeader::decode(&bytes(&zone["header"])).unwrap();
    let key = header.unlock_with_password(text(&zone["password"]).as_bytes()).unwrap();
    assert_eq!(key.expose()[..], bytes(&zone["key"]));
    assert_eq!(header.unlock_with_master(&master_key).unwrap().expose(), key.expose());
    assert_eq!(header.encode(), bytes(&zone["header"]));
    assert_eq!(key.derive(SubkeyPurpose::IndexDb, &id(&zone["id"])).expose()[..], bytes(&zone["indexKey"]));
}

#[test]
fn the_files_open_with_the_key_of_their_zone() {
    let examples = examples();
    let zone = &examples["zone"];
    let zone_key = SecretKey::from_bytes(bytes(&zone["key"]).try_into().unwrap());
    let files = examples["files"].as_array().unwrap();
    assert_eq!(files.len(), 4);
    let open_key = |file: &Value| {
        let context = [id(&zone["id"]), id(&file["id"])].concat();
        let wrapped = WrappedKey(bytes(&file["wrappedKey"]).try_into().unwrap());
        let key = unwrap(&zone_key, WrapPurpose::FileKey, &context, &wrapped).unwrap();
        assert_eq!(key.expose()[..], bytes(&file["key"]), "{}", file["what"]);
        key
    };
    for file in files {
        let (key, file_id) = (open_key(file), id(&file["id"]));
        let stream = if text(&file["stream"]) == "thumbnail" { StreamKind::Thumbnail } else { StreamKind::Content };
        assert_eq!(decrypt_from_slice(&key, &file_id, stream, &bytes(&file["container"])).unwrap(), bytes(&file["plaintext"]), "{}", file["what"]);
    }

    // The long one is not written in full, so it is made again here, block by block, as the document says.
    let long = &examples["longFile"];
    let (key, file_id, header) = (open_key(long), id(&long["id"]), bytes(&long["header"]));
    let plain: Vec<u8> = (0..long["plaintextSize"].as_u64().unwrap()).map(|i| (i % 251) as u8).collect();
    let container_key = key.derive(SubkeyPurpose::FileContent, &[&[1u8][..], &file_id[..]].concat());
    let cipher = XChaCha20Poly1305::new(container_key.expose().into());
    let mut container = header.clone();
    for (i, block) in [&plain[..1 << 14], &plain[1 << 14..]].into_iter().enumerate() {
        let nonce: [u8; 24] = [&header[25..44], &[0, 0, 0, i as u8, i as u8][..]].concat().try_into().unwrap();
        let mut sealed = block.to_vec();
        cipher.encrypt_in_place((&nonce).into(), &header, &mut sealed).unwrap();
        container.extend(sealed);
    }
    assert!(container.ends_with(&bytes(&long["lastBlock"])));
    assert_eq!(container.len() as u64, long["containerSize"].as_u64().unwrap());
    assert_eq!(Sha256::digest(&container)[..], bytes(&long["containerSha256"]));
    assert_eq!(decrypt_from_slice(&key, &file_id, StreamKind::Content, &container).unwrap(), plain);
}

#[test]
fn the_backup_opens_with_its_password() {
    let example = &examples()["backup"];
    let mut file = Cursor::new(bytes(&example["file"]));
    let header = backup::read_header(&mut file).unwrap();
    let key = header.unlock(text(&example["password"]).as_bytes()).unwrap();
    assert_eq!(key.expose()[..], bytes(&example["key"]));
    let mut plain = Vec::new();
    backup::read(file, &header, &key).unwrap().read_to_end(&mut plain).unwrap();
    assert_eq!(plain, bytes(&example["plaintext"]));
}
