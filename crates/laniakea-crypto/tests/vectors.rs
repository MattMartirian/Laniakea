//! Official test vectors for every primitive this crate builds on (GDD 11,
//! "Vectores oficiales"). If one of these fails, a dependency changed
//! behaviour and nothing else in the crate can be trusted.

use aes_gcm::{Aes256Gcm, KeyInit as _};
use chacha20poly1305::{XChaCha20Poly1305, aead::AeadInOut};
use hex_literal::hex;

/// draft-irtf-cfrg-xchacha-03, appendix A.3.1.
#[test]
fn xchacha20poly1305_draft_a_3_1() {
    let key = hex!("808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f");
    let nonce = hex!("404142434445464748494a4b4c4d4e4f5051525354555657");
    let aad = hex!("50515253c0c1c2c3c4c5c6c7");
    let plaintext = hex!(
        "4c616469657320616e642047656e746c656d656e206f662074686520636c6173"
        "73206f66202739393a204966204920636f756c64206f6666657220796f75206f"
        "6e6c79206f6e652074697020666f7220746865206675747572652c2073756e73"
        "637265656e20776f756c642062652069742e"
    );
    let expected = hex!(
        "bd6d179d3e83d43b9576579493c0e939572a1700252bfaccbed2902c21396cbb"
        "731c7f1b0b4aa6440bf3a82f4eda7e39ae64c6708c54c216cb96b72e1213b452"
        "2f8c9ba40db5d945b11b69b982c1bb9e3f3fac2bc369488f76b2383565d3fff9"
        "21f9664c97637da9768812f615c68b13b52e"
        "c0875924c1c7987947deafd8780acf49"
    );
    let cipher = XChaCha20Poly1305::new((&key).into());
    let nonce = (&nonce).into();
    let mut buf = plaintext.to_vec();
    cipher.encrypt_in_place(nonce, &aad, &mut buf).unwrap();
    assert_eq!(buf, expected);
    cipher.decrypt_in_place(nonce, &aad, &mut buf).unwrap();
    assert_eq!(buf, plaintext);
}

/// The Galois/Counter Mode of Operation (McGrew, Viega), test case 16
/// (AES-256, with associated data), also in NIST's GCM test set.
#[test]
fn aes256gcm_gcm_spec_test_case_16() {
    let key = hex!("feffe9928665731c6d6a8f9467308308feffe9928665731c6d6a8f9467308308");
    let nonce = hex!("cafebabefacedbaddecaf888");
    let aad = hex!("feedfacedeadbeeffeedfacedeadbeefabaddad2");
    let plaintext = hex!(
        "d9313225f88406e5a55909c5aff5269a86a7a9531534f7da2e4c303d8a318a72"
        "1c3c0c95956809532fcf0e2449a6b525b16aedf5aa0de657ba637b39"
    );
    let expected = hex!(
        "522dc1f099567d07f47f37a32a84427d643a8cdcbfe5c0c97598a2bd2555d1aa"
        "8cb08e48590dbb3da7b08b1056828838c5f61e6393ba7a0abcc9f662"
        "76fc6ece0f4e1768cddf8853bb2d551b"
    );
    let cipher = Aes256Gcm::new((&key).into());
    let nonce = (&nonce).into();
    let mut buf = plaintext.to_vec();
    cipher.encrypt_in_place(nonce, &aad, &mut buf).unwrap();
    assert_eq!(buf, expected);
    cipher.decrypt_in_place(nonce, &aad, &mut buf).unwrap();
    assert_eq!(buf, plaintext);
}

/// RFC 9106 section 5.3 (Argon2id v1.3 with secret and associated data).
#[test]
fn argon2id_rfc9106_5_3() {
    use argon2::{Algorithm, Argon2, AssociatedData, ParamsBuilder, Version};
    let params = ParamsBuilder::new()
        .m_cost(32)
        .t_cost(3)
        .p_cost(4)
        .output_len(32)
        .data(AssociatedData::new(&[0x04; 12]).unwrap())
        .build()
        .unwrap();
    let secret = [0x03u8; 8];
    let argon =
        Argon2::new_with_secret(&secret, Algorithm::Argon2id, Version::V0x13, params).unwrap();
    let mut out = [0u8; 32];
    argon
        .hash_password_into(&[0x01; 32], &[0x02; 16], &mut out)
        .unwrap();
    assert_eq!(
        out,
        hex!("0d640df58d78766c08c037a34a8b53c9d01ef0452d75b65eb52520e96b01e659")
    );
}

/// RFC 5869 appendix A.1 (HKDF-SHA256, test case 1).
#[test]
fn hkdf_sha256_rfc5869_a_1() {
    let hk =
        hkdf::Hkdf::<sha2::Sha256>::new(Some(&hex!("000102030405060708090a0b0c")), &[0x0b; 22]);
    let mut okm = [0u8; 42];
    hk.expand(&hex!("f0f1f2f3f4f5f6f7f8f9"), &mut okm).unwrap();
    assert_eq!(
        okm,
        hex!(
            "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865"
        )
    );
}

/// Our wrapper must give exactly what the argon2 crate gives for the same
/// inputs (no hidden pepper, no reordering of parameters).
#[test]
fn derive_key_matches_argon2_crate() {
    use argon2::{Algorithm, Argon2, Params, Version};
    use laniakea_crypto::password::{KdfParams, derive_key};
    let p = KdfParams {
        m_kib: 1024,
        t: 2,
        p: 2,
    };
    let salt = [7u8; 16];
    let ours = derive_key(b"correct horse", &salt, &p).unwrap();
    let mut theirs = [0u8; 32];
    Argon2::new(
        Algorithm::Argon2id,
        Version::V0x13,
        Params::new(1024, 2, 2, Some(32)).unwrap(),
    )
    .hash_password_into(b"correct horse", &salt, &mut theirs)
    .unwrap();
    assert_eq!(ours.expose(), &theirs);
}
