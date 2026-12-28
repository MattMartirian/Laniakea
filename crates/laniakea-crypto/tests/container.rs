//! Container tests: round trip, random access, tamper, truncation,
//! reordering, extension and swap detection (GDD 11: "Ida y vuelta",
//! "Manipulación").

use std::io::{Cursor, Read, Seek, SeekFrom, Write};

use laniakea_crypto::Error;
use laniakea_crypto::container::{
    Algorithm, DecryptReader, EncryptWriter, HEADER_LEN, Params, SealedPart, Shape, StreamKind, TAG_LEN, decrypt_from_slice, encrypt_to_vec, open_blocks,
};
use laniakea_crypto::keys::{SecretKey, new_id};

const SMALL: Params = Params { algorithm: Algorithm::XChaCha20Poly1305, block_log2: 14 }; // 16 KiB
const ALGS: [Algorithm; 2] = [Algorithm::XChaCha20Poly1305, Algorithm::Aes256Gcm];

fn data(len: usize) -> Vec<u8> {
    // Deterministic, non-repeating-ish pattern.
    (0..len).map(|i| (i.wrapping_mul(2654435761) >> 7) as u8).collect()
}

#[test]
fn round_trip_sizes() {
    let bs = SMALL.block_size();
    for alg in ALGS {
        let params = Params { algorithm: alg, ..SMALL };
        for len in [0, 1, bs - 1, bs, bs + 1, 2 * bs, 3 * bs + 17] {
            let key = SecretKey::generate();
            let id = new_id();
            let pt = data(len);
            let ct = encrypt_to_vec(&key, id, StreamKind::Content, params, &pt);
            let blocks = len.div_ceil(bs).max(1);
            assert_eq!(ct.len(), HEADER_LEN + len + blocks * TAG_LEN, "len {len}");
            assert_eq!(decrypt_from_slice(&key, &id, StreamKind::Content, &ct).unwrap(), pt, "len {len}");
        }
    }
}

#[test]
fn random_access_matches_plaintext() {
    let key = SecretKey::generate();
    let id = new_id();
    let pt = data(10 * SMALL.block_size() + 1234);
    let ct = encrypt_to_vec(&key, id, StreamKind::Content, SMALL, &pt);
    let mut r = DecryptReader::new(Cursor::new(&ct), &key, &id, StreamKind::Content).unwrap();
    assert_eq!(r.plaintext_len(), pt.len() as u64);
    // Reads that start mid-block and cross block boundaries, in any order.
    for &(start, len) in &[(0usize, 10usize), (16380, 10), (100_000, 50_000), (pt.len() - 5, 5), (5, 40_000)] {
        r.seek(SeekFrom::Start(start as u64)).unwrap();
        let mut buf = vec![0u8; len];
        r.read_exact(&mut buf).unwrap();
        assert_eq!(buf, pt[start..start + len]);
    }
    r.seek(SeekFrom::End(-3)).unwrap();
    let mut tail = Vec::new();
    r.read_to_end(&mut tail).unwrap();
    assert_eq!(tail, pt[pt.len() - 3..]);
}

#[test]
fn every_flipped_byte_is_detected() {
    let key = SecretKey::generate();
    let id = new_id();
    let pt = data(2 * SMALL.block_size() + 100);
    let ct = encrypt_to_vec(&key, id, StreamKind::Content, SMALL, &pt);
    // Every header byte, and a sample of body bytes in each block and tag.
    let body_positions = (HEADER_LEN..ct.len()).step_by(997).chain([ct.len() - 1, HEADER_LEN]);
    for pos in (0..HEADER_LEN).chain(body_positions) {
        let mut bad = ct.clone();
        bad[pos] ^= 0x80;
        assert!(decrypt_from_slice(&key, &id, StreamKind::Content, &bad).is_err(), "byte {pos} not detected");
    }
}

#[test]
fn truncation_is_detected() {
    let key = SecretKey::generate();
    let id = new_id();
    let bs = SMALL.block_size();
    let pt = data(3 * bs);
    let ct = encrypt_to_vec(&key, id, StreamKind::Content, SMALL, &pt);
    let sealed = bs + TAG_LEN;
    // Cut exactly at block boundaries (the dangerous case) and mid-block.
    for cut in [HEADER_LEN, HEADER_LEN + sealed, HEADER_LEN + 2 * sealed, HEADER_LEN + 5, ct.len() - 1] {
        let r = decrypt_from_slice(&key, &id, StreamKind::Content, &ct[..cut]);
        assert_eq!(r, Err(Error::Authentication), "cut at {cut}");
    }
    // Random access to an intact early block still works, but reading to
    // the end of a truncated file fails.
    let cut = &ct[..HEADER_LEN + 2 * sealed];
    let mut r = DecryptReader::new(Cursor::new(cut), &key, &id, StreamKind::Content).unwrap();
    assert_eq!(r.block(0).unwrap(), &pt[..bs]);
    assert_eq!(r.verify_all(), Err(Error::Authentication));
}

#[test]
fn extension_is_detected() {
    let key = SecretKey::generate();
    let id = new_id();
    let pt = data(2 * SMALL.block_size());
    let mut ct = encrypt_to_vec(&key, id, StreamKind::Content, SMALL, &pt);
    let sealed = SMALL.block_size() + TAG_LEN;
    // Append a copy of the first block: the real last block is now not last.
    let first = ct[HEADER_LEN..HEADER_LEN + sealed].to_vec();
    ct.extend_from_slice(&first);
    assert_eq!(decrypt_from_slice(&key, &id, StreamKind::Content, &ct), Err(Error::Authentication));
}

#[test]
fn reordering_is_detected() {
    let key = SecretKey::generate();
    let id = new_id();
    let pt = data(3 * SMALL.block_size());
    let ct = encrypt_to_vec(&key, id, StreamKind::Content, SMALL, &pt);
    let sealed = SMALL.block_size() + TAG_LEN;
    let mut swapped = ct.clone();
    let (a, b) = (HEADER_LEN, HEADER_LEN + sealed);
    let block0 = ct[a..a + sealed].to_vec();
    swapped[a..a + sealed].copy_from_slice(&ct[b..b + sealed]);
    swapped[b..b + sealed].copy_from_slice(&block0);
    assert_eq!(decrypt_from_slice(&key, &id, StreamKind::Content, &swapped), Err(Error::Authentication));
}

#[test]
fn swaps_between_files_and_kinds_are_detected() {
    let key = SecretKey::generate();
    let (id_a, id_b) = (new_id(), new_id());
    let pt = data(1000);
    let ct_a = encrypt_to_vec(&key, id_a, StreamKind::Content, SMALL, &pt);
    // The index says this slot holds file B: A's container is refused even
    // under the same key.
    assert_eq!(decrypt_from_slice(&key, &id_b, StreamKind::Content, &ct_a), Err(Error::Authentication));
    // A thumbnail can't be passed off as content.
    assert_eq!(decrypt_from_slice(&key, &id_a, StreamKind::Thumbnail, &ct_a), Err(Error::Authentication));
    // Splicing a block from another file with the same key fails too.
    let ct_b = encrypt_to_vec(&key, id_b, StreamKind::Content, SMALL, &pt);
    let mut spliced = ct_a.clone();
    spliced[HEADER_LEN..].copy_from_slice(&ct_b[HEADER_LEN..]);
    assert_eq!(decrypt_from_slice(&key, &id_a, StreamKind::Content, &spliced), Err(Error::Authentication));
}

#[test]
fn wrong_key_fails() {
    let id = new_id();
    let ct = encrypt_to_vec(&SecretKey::generate(), id, StreamKind::Content, SMALL, b"hello");
    assert_eq!(decrypt_from_slice(&SecretKey::generate(), &id, StreamKind::Content, &ct), Err(Error::Authentication));
}

#[test]
fn same_plaintext_encrypts_differently() {
    // Fresh nonce prefix per container, even with the same key and id.
    let key = SecretKey::generate();
    let id = new_id();
    let a = encrypt_to_vec(&key, id, StreamKind::Content, SMALL, b"same");
    let b = encrypt_to_vec(&key, id, StreamKind::Content, SMALL, b"same");
    assert_ne!(a, b);
}

#[test]
fn newer_version_is_refused() {
    let key = SecretKey::generate();
    let id = new_id();
    let mut ct = encrypt_to_vec(&key, id, StreamKind::Content, SMALL, b"x");
    ct[4] = 2; // format version 2
    assert_eq!(decrypt_from_slice(&key, &id, StreamKind::Content, &ct), Err(Error::UnsupportedVersion(2)));
}

#[test]
fn blocks_done_in_batches_make_the_same_container_as_one_by_one() {
    let (key, id, params) = (SecretKey::generate(), [9u8; 16], Params { algorithm: Algorithm::XChaCha20Poly1305, block_log2: 14 });
    let block = params.block_size();
    // Around the end of a block, of a batch of four, and of several.
    for len in [0, 1, block, 4 * block - 1, 4 * block, 4 * block + 1, 9 * block, 13 * block + 7] {
        let content: Vec<u8> = (0..len).map(|i| (i / 3 % 251) as u8).collect();
        let write = |batch: usize| {
            let mut writer = EncryptWriter::new(Vec::new(), &key, id, StreamKind::Content, params).unwrap().with_batch(batch);
            // Pieces that do not line up with the blocks.
            content.chunks(5000).for_each(|piece| writer.write_all(piece).unwrap());
            writer.finish().unwrap()
        };
        let read = |file: &[u8], batch: usize| {
            let mut out = Vec::new();
            DecryptReader::new(Cursor::new(file), &key, &id, StreamKind::Content).unwrap().with_batch(batch).read_to_end(&mut out).map(|_| out)
        };
        let (single, batched) = (write(1), write(4));
        assert_eq!(single.len(), batched.len());
        assert!(read(&single, 4).unwrap() == content && read(&batched, 1).unwrap() == content, "{len} bytes");
        // Any block damaged, or a container cut at a block, is noticed in batches too.
        for at in (HEADER_LEN..batched.len()).step_by(block + TAG_LEN) {
            let mut bad = batched.clone();
            bad[at] ^= 1;
            assert!(read(&bad, 4).is_err());
            assert!(at == HEADER_LEN || read(&batched[..at], 4).is_err());
        }
    }
}

#[test]
fn blocks_open_on_their_own_and_a_cut_or_moved_one_does_not() {
    let (key, id) = (SecretKey::generate(), new_id());
    for len in [0, 1, 65_536, 65_537, 300_000] {
        let plain = data(len);
        let sealed = encrypt_to_vec(&key, id, StreamKind::Content, Params::DEFAULT, &plain);
        let header: [u8; HEADER_LEN] = sealed[..HEADER_LEN].try_into().unwrap();
        let shape = Shape::new(Params::DEFAULT, sealed.len() as u64).unwrap();
        assert_eq!(shape.plaintext_len, len as u64);
        let part = |blocks: std::ops::Range<u64>| {
            let bytes = shape.sealed(blocks);
            &sealed[bytes.start as usize..bytes.end as usize]
        };
        let open = |first, total: usize, bytes: &[u8]| {
            open_blocks(&key, &id, StreamKind::Content, SealedPart { header: &header, container_len: total as u64, first, blocks: bytes })
        };
        let mut joined = Vec::new();
        for first in (0..shape.blocks).step_by(2) {
            joined.extend(open(first, sealed.len(), part(first..(first + 2).min(shape.blocks))).unwrap());
        }
        assert_eq!(joined, plain);
        assert!(open(shape.blocks, sealed.len(), part(0..1)).is_err(), "past the end");
        if shape.blocks > 1 {
            assert!(open(1, sealed.len(), part(0..1)).is_err(), "another place");
            let cut = shape.sealed(0..shape.blocks - 1).end as usize;
            assert!(open(shape.blocks - 2, cut, part(shape.blocks - 2..shape.blocks - 1)).is_err(), "the last block of a file cut short");
        }
    }
}
