//! Tests for `files.rs`, kept out of the source file (docs/CODE_STANDARDS.md).

use super::*;

#[test]
fn ids_and_paths() {
    assert!(valid_id("fm-ghost-arcade"));
    for bad in ["", "-x", "Ghost", "a--b", "default-x", "con", "com1", "lpt9", &"a".repeat(65)] {
        assert!(!valid_id(bad), "{bad}");
    }
    assert!(safe_path("manifest.json"));
    assert!(safe_path("viewmodel/fm-ghost-arcade.pack"));
    assert!(safe_path("variants/red/audio/fire.wav"));
    for bad in ["other.json", "viewmodel/x.exe", "audio/../x.wav", "audio/.wav", "ui/aux.png", "x/a.png", "audio/a."] {
        assert!(!safe_path(bad), "{bad}");
    }
    assert!(safe_dir("variants/red"));
    assert!(!safe_dir("docs"));
}

#[test]
fn header_matches_upstream_layout() {
    let files = vec![("manifest.json".to_string(), 10), ("viewmodel/a.pack".to_string(), 5)];
    let h = header(&files).unwrap();
    let index = br#"[["manifest.json",10],["viewmodel/a.pack",5]]"#;
    assert_eq!(&h[..4], &(index.len() as u32).to_le_bytes());
    assert_eq!(&h[4..], index);
    assert!(header(&[("viewmodel/a.pack".to_string(), 5)]).is_err());
}

#[test]
fn git_blob_ids_and_versions() {
    // `git hash-object` of "hello\n".
    assert_eq!(git_oid(b"hello\n"), "ce013625030ba8dba906f756967f9e9ca394464a");
    assert!(version("2.0.0").unwrap() > version("1.99.99").unwrap());
    assert!(version("2.0").is_err());
}

#[test]
fn reads_a_folder_tree() {
    let dir = std::env::temp_dir().join(format!("aimpro-skin-files-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("viewmodel")).unwrap();
    std::fs::write(dir.join("manifest.json"), r#"{"files":{"viewmodel/x.pack":{"bytes":3,"sha256":"bad"}}}"#).unwrap();
    std::fs::write(dir.join("viewmodel/x.pack"), b"abc").unwrap();
    std::fs::write(dir.join(RECEIPT), b"{}").unwrap();
    let tree = read_tree(&dir).unwrap();
    assert_eq!(tree.blobs.len(), 2);
    assert_eq!(tree.blobs["viewmodel/x.pack"].oid, git_oid(b"abc"));
    assert!(validate_manifests(&dir, &tree).unwrap_err().contains("viewmodel/x.pack"));
    std::fs::write(dir.join("stray.txt"), b"x").unwrap();
    assert!(read_tree(&dir).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}
