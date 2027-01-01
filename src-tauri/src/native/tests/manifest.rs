//! Tests for `manifest.rs`, kept out of the source file (docs/CODE_STANDARDS.md).

use super::*;

fn entry(path: &str, part: u32, offset: u64, length: u64) -> Entry {
    Entry { path: path.into(), size: length, sha256: "a".repeat(64), tag: "v2.0.0".into(), part, offset, length, gz: false }
}

#[test]
fn keeps_only_checked_native_files() {
    let json = r#"{"format":2,"version":"2.0.0","electron":"x","files":[
        {"path":"app.asar","size":1,"sha256":"%","tag":"v2.0.0","part":1,"offset":0,"length":1,"gz":false},
        {"path":"native/aimval-engine.exe","size":5,"sha256":"%","tag":"v2.0.0","part":1,"offset":1,"length":5,"gz":true}]}"#
        .replace('%', &"b".repeat(64));
    let list = native_entries(json.as_bytes(), "2.0.0").unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].path, "aimval-engine.exe");
    assert!(native_entries(json.as_bytes(), "2.0.1").is_err());
    let evil = json.replace("native/aimval-engine.exe", "native/../evil.exe");
    assert!(native_entries(evil.as_bytes(), "2.0.0").is_err());
}

#[test]
fn paths() {
    assert!(safe_relative("assets-local/content/maps/ascent.map11"));
    for bad in ["", "/x", "a/../b", "a\\b", "c:/x", "a//b", "a/./b", "a?b"] {
        assert!(!safe_relative(bad), "{bad}");
    }
    assert_eq!(map_of("assets-local/content/maps/ascent.map11"), Some("ascent"));
    assert_eq!(map_of("assets-local/content/maps/jam.doors/turn.wav"), Some("jam"));
    assert_eq!(map_of("assets-local/content/agents/tp/x"), None);
}

#[test]
fn merges_close_files_of_one_pack() {
    let ranges = group_ranges(vec![
        entry("b", 1, 100, 50),
        entry("a", 1, 0, 100),
        entry("far", 1, 100 + 50 + MERGE_GAP + 1, 10),
        entry("other-pack", 2, 0, 10),
        entry("big", 3, 0, MAX_RANGE),
        entry("next", 3, MAX_RANGE, 1),
    ]);
    let shape: Vec<(u32, u64, u64, usize)> = ranges.iter().map(|r| (r.part, r.start, r.end, r.files.len())).collect();
    assert_eq!(shape, vec![
        (1, 0, 150, 2),
        (1, 150 + MERGE_GAP + 1, 150 + MERGE_GAP + 11, 1),
        (2, 0, 10, 1),
        (3, 0, MAX_RANGE, 1),
        (3, MAX_RANGE, MAX_RANGE + 1, 1),
    ]);
    assert_eq!(ranges[0].url(), "https://github.com/mreshnaan/open-aim-backup/releases/download/v2.0.0/openVaim-pack-1.bin");
}
