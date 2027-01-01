//! Tests for `github.rs`, kept out of the source file (docs/CODE_STANDARDS.md).

use super::*;
use serde_json::json;

fn sha(n: u8) -> String {
    format!("{:040x}", n)
}

#[test]
fn reads_complete_folders_and_skips_broken_ones() {
    let doc = json!({ "sha": sha(1), "truncated": false, "tree": [
        { "path": ".gitkeep", "type": "blob", "mode": "100644", "sha": sha(2), "size": 1 },
        { "path": "my-ghost", "type": "tree", "mode": "040000", "sha": sha(3) },
        { "path": "my-ghost/manifest.json", "type": "blob", "mode": "100644", "sha": sha(4), "size": 100 },
        { "path": "my-ghost/viewmodel", "type": "tree", "mode": "040000", "sha": sha(5) },
        { "path": "my-ghost/viewmodel/my-ghost.pack", "type": "blob", "mode": "100644", "sha": sha(6), "size": 900 },
        { "path": "no-pack", "type": "tree", "mode": "040000", "sha": sha(7) },
        { "path": "no-pack/manifest.json", "type": "blob", "mode": "100644", "sha": sha(8), "size": 10 },
    ]});
    let mut rejected = Vec::new();
    let rows = parse_tree(&doc, &mut |e| rejected.push(e)).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].id.as_str(), rows[0].bytes, rows[0].files.len()), ("my-ghost", 1000, 2));
    assert!(rejected[0].starts_with("no-pack:"));
}

#[test]
fn refuses_unsafe_answers() {
    let truncated = json!({ "sha": sha(1), "truncated": true, "tree": [] });
    assert!(parse_tree(&truncated, &mut |_| {}).is_err());
    let evil = json!({ "sha": sha(1), "truncated": false, "tree": [
        { "path": "my-ghost", "type": "tree", "mode": "040000", "sha": sha(3) },
        { "path": "my-ghost/run.exe", "type": "blob", "mode": "100755", "sha": sha(4), "size": 1 },
    ]});
    assert!(parse_tree(&evil, &mut |_| {}).is_err());
}
