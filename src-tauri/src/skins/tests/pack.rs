//! Tests for `pack.rs`, kept out of the source file (docs/CODE_STANDARDS.md).

use super::*;

/// A v1 pack holding `blobs` (name, payload).
fn pack(blobs: &[(&str, &[u8])]) -> Vec<u8> {
    let mut body = (blobs.len() as u64).to_le_bytes().to_vec();
    for (name, data) in blobs {
        body.extend((name.len() as u64).to_le_bytes());
        body.extend(name.as_bytes());
        body.extend((data.len() as u64).to_le_bytes());
        body.extend(*data);
    }
    let mut out = b"AIMVALPK".to_vec();
    out.extend(1u32.to_le_bytes());
    out.extend([0u8; 8]);
    let total = 76 + body.len() as u64;
    out.extend((total - 36).to_le_bytes());
    out.extend([0u8; 48]);
    out.extend(body);
    out
}

fn write(name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("aimpro-pack-{}-{name}", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn reads_v1_pack_index() {
    let path = write("ok", &pack(&[("aim-viewmodel/x.json", b"{}"), ("aim-viewmodel/x.bin", b"1234"), ("empty", b"")]));
    let blobs = check_pack(&path, "x", false).unwrap();
    assert!(blobs.contains("aim-viewmodel/x.bin") && !blobs.contains("empty"));
    assert!(check_pack(&path, "other", false).unwrap_err().contains("missing internal model data"));
    assert!(check_pack(&path, "other", true).is_ok());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn refuses_damaged_packs() {
    let mut bytes = pack(&[("aim-viewmodel/x.json", b"{}"), ("aim-viewmodel/x.bin", b"1234")]);
    bytes.pop();
    let path = write("cut", &bytes);
    assert!(check_pack(&path, "x", false).is_err());
    std::fs::remove_file(path).unwrap();
    let path = write("junk", &[7u8; 100]);
    assert!(check_pack(&path, "x", false).is_err());
    std::fs::remove_file(path).unwrap();
}
