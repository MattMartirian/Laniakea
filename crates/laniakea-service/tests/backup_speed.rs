//! How fast a backup is made, checked and restored. Not part of a normal run: it writes a gigabyte and a half.
//!
//! ```text
//! cargo test --release -p laniakea-service --test backup_speed -- --ignored --nocapture
//! ```

use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Write};
use std::time::Instant;

use laniakea_core::{BackupParts, Library, check_backup, restore_backup};
use laniakea_crypto::backup::{self, BackupHeader};
use laniakea_crypto::password::KdfParams;

/// Bytes that do not compress and are quick to make.
fn noise(len: usize, seed: u64) -> Vec<u8> {
    let mut state = seed | 1;
    (0..len.div_ceil(8))
        .flat_map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state.to_le_bytes()
        })
        .take(len)
        .collect()
}

#[test]
#[ignore = "measures speed on 400 MB"]
fn a_backup_of_400_mb() {
    let tmp = tempfile::tempdir().unwrap();
    let library = Library::open(&tmp.path().join("library")).unwrap();
    let public = tmp.path().join("library/Public");
    // Photos and a few videos, and the many small files that thumbnails are.
    for n in 0..60 {
        fs::write(public.join(format!("photo-{n}.jpg")), noise(4_000_000, n)).unwrap();
    }
    for n in 0..4 {
        fs::write(public.join(format!("video-{n}.mp4")), noise(30_000_000, 100 + n)).unwrap();
    }
    for n in 0..2000 {
        fs::write(public.join(format!("small-{n}.webp")), noise(20_000, 200 + n)).unwrap();
    }

    let (header, key) = BackupHeader::create(b"throwaway", KdfParams::MIN).unwrap();
    let file = tmp.path().join("copy.lkbackup");
    let timed = |what: &str, work: &mut dyn FnMut() -> u64| {
        let began = Instant::now();
        let bytes = work();
        let took = began.elapsed().as_secs_f64();
        println!("{what:<8} {took:6.2} s {:7.0} MB/s", bytes as f64 / 1e6 / took);
    };
    let content = || backup::read(BufReader::with_capacity(1 << 20, File::open(&file).unwrap()), &header, &key).unwrap();
    timed("write", &mut || {
        let copy = library.begin_backup(BackupParts::ALL).unwrap();
        let info = copy.measure().unwrap();
        let mut out = backup::write(BufWriter::with_capacity(1 << 20, File::create(&file).unwrap()), &header, &key).unwrap();
        assert!(copy.write(&info, &[], &mut out, &mut |_| Ok(())).unwrap().is_empty());
        let mut done = out.finish().unwrap();
        done.flush().unwrap();
        done.get_ref().sync_all().unwrap();
        info.bytes
    });
    timed("check", &mut || check_backup(&mut content(), &mut |_| Ok(())).unwrap().0.bytes);
    timed("restore", &mut || restore_backup(&mut content(), &tmp.path().join("restored"), &mut |_| Ok(())).unwrap().0.bytes);
}
