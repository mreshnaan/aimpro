//! Tests for `download.rs`, kept out of the source file (docs/CODE_STANDARDS.md).

use super::*;
use flate2::{write::GzEncoder, Compression};
use std::io::Write;

fn entry(data: &[u8], gz: bool, length: u64) -> Entry {
    Entry {
        path: "x/y.bin".into(), size: data.len() as u64, sha256: hex::encode(Sha256::digest(data)),
        tag: "v2.0.0".into(), part: 1, offset: 0, length, gz,
    }
}

#[test]
fn checks_size_and_hash() {
    let data = b"native engine bytes".to_vec();
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(&data).unwrap();
    let packed = gz.finish().unwrap();
    assert_eq!(unpack_checked(&packed, &entry(&data, true, packed.len() as u64)), Some(data.clone()));
    assert_eq!(unpack_checked(&data, &entry(&data, false, data.len() as u64)), Some(data.clone()));
    assert_eq!(unpack_checked(b"tampered bytes here", &entry(&data, false, 19)), None);
}

#[test]
fn writes_each_file_of_a_range_and_finds_missing() {
    let root = std::env::temp_dir().join(format!("aimpro-native-test-{}", std::process::id()));
    let (a, b) = (b"first".to_vec(), b"second!".to_vec());
    let mut fa = entry(&a, false, 5);
    fa.path = "a.bin".into();
    let mut fb = entry(&b, false, 7);
    fb.path = "sub/b.bin".into();
    fb.offset = 8; // a 3-byte gap between the two files
    let range = Range { tag: "v2.0.0".into(), part: 1, start: 0, end: 15, files: vec![fa.clone(), fb.clone()] };
    assert_eq!(missing(&root, &[fa.clone(), fb.clone()]).len(), 2);
    write_range(&root, &range, b"firstXXXsecond!").unwrap();
    assert_eq!(std::fs::read(root.join("sub/b.bin")).unwrap(), b);
    assert!(missing(&root, &[fa, fb]).is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn big_files_are_written_piece_by_piece_and_checked_on_disk() {
    let data: Vec<u8> = (0..10_000u32).map(|i| (i % 251) as u8).collect();
    let path = std::env::temp_dir().join(format!("aimpro-stream-test-{}.bin", std::process::id()));
    let file = std::fs::File::create(&path).unwrap();
    file.set_len(data.len() as u64).unwrap();
    // Pieces arrive out of order.
    write_at(&file, 6000, &data[6000..]).unwrap();
    write_at(&file, 0, &data[..6000]).unwrap();
    drop(file);
    assert!(file_matches(&path, &entry(&data, false, data.len() as u64)));
    let mut wrong = data.clone();
    wrong[0] ^= 1;
    assert!(!file_matches(&path, &entry(&wrong, false, data.len() as u64)));
    std::fs::remove_file(&path).unwrap();
    assert!(!streams(&Range { tag: "v2.0.0".into(), part: 1, start: 0, end: 10, files: vec![entry(&data, false, 10)] }));
}
