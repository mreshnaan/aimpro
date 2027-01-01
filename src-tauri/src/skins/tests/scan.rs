//! Tests for `scan.rs` (and the feature checks it runs), kept out of the source file (docs/CODE_STANDARDS.md).

use super::*;

/// A minimal v1 pack holding the model of `id`.
fn pack(id: &str) -> Vec<u8> {
    let blobs = [(format!("aim-viewmodel/{id}.json"), b"{}".to_vec()), (format!("aim-viewmodel/{id}.bin"), b"12".to_vec())];
    let mut body = (blobs.len() as u64).to_le_bytes().to_vec();
    for (name, data) in &blobs {
        body.extend((name.len() as u64).to_le_bytes());
        body.extend(name.as_bytes());
        body.extend((data.len() as u64).to_le_bytes());
        body.extend(data);
    }
    let mut out = b"AIMVALPK".to_vec();
    out.extend(1u32.to_le_bytes());
    out.extend([0u8; 8]);
    out.extend((76 + body.len() as u64 - 36).to_le_bytes());
    out.extend([0u8; 48]);
    out.extend(body);
    out
}

fn png() -> Vec<u8> {
    let mut p = vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, b'I', b'H', b'D', b'R'];
    p.extend(64u32.to_be_bytes());
    p.extend(64u32.to_be_bytes());
    p
}

fn skin(root: &Path, id: &str, weapon: &str) {
    let dir = root.join(id);
    std::fs::create_dir_all(dir.join("viewmodel")).unwrap();
    std::fs::create_dir_all(dir.join("ui")).unwrap();
    std::fs::create_dir_all(dir.join("audio")).unwrap();
    std::fs::write(dir.join("manifest.json"), format!(r#"{{"id":"{id}","version":1,"weapon":"{weapon}","name":"My {id}"}}"#)).unwrap();
    std::fs::write(dir.join(format!("viewmodel/{id}.pack")), pack(id)).unwrap();
    std::fs::write(dir.join("ui/thumbnail.png"), png()).unwrap();
    std::fs::write(dir.join("audio/fire.wav"), b"RIFF").unwrap();
    std::fs::write(dir.join("audio/notes.wav"), b"RIFF").unwrap(); // not a known cue: ignored
}

#[test]
fn scans_skins_variants_and_rejects_bad_folders() {
    let root = std::env::temp_dir().join(format!("aimpro-scan-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    skin(&root, "my-vandal", "vandal");
    let variant = root.join("my-vandal/variants/red");
    std::fs::create_dir_all(&variant).unwrap();
    std::fs::write(variant.join("variant.json"), r##"{"version":1,"name":"Red","swatch":"#ff0000"}"##).unwrap();
    skin(&root, "vandal", "vandal"); // a weapon name is reserved
    skin(&root, "bad-weapon", "rocket");
    let reserved: HashSet<String> = WEAPONS.iter().map(|w| w.to_string()).collect();
    let catalog = scan(&root, &reserved);
    let ids: Vec<&str> = catalog.list.iter().map(|s| s["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["my-vandal", "my-vandal--red"]);
    assert_eq!(catalog.list[0]["variant"], "Standard");
    assert_eq!(catalog.list[1]["swatch"], "#ff0000");
    assert_eq!(catalog.errors.len(), 2, "{:?}", catalog.errors);
    assert!(catalog.thumbnail("/aim-ui/collection/vandal--my-vandal.png").is_some());
    let env = catalog.env();
    assert_eq!(env[1].1, "my-vandal:vandal:a;my-vandal--red:vandal:Da");
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_checksum_mismatch_rejects_the_skin() {
    let root = std::env::temp_dir().join(format!("aimpro-scan-sum-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    skin(&root, "my-ghost", "ghost");
    std::fs::write(root.join("my-ghost/manifest.json"),
        r#"{"id":"my-ghost","version":1,"weapon":"ghost","name":"G","files":{"viewmodel/my-ghost.pack":{"bytes":1,"sha256":"x"}}}"#).unwrap();
    let catalog = scan(&root, &HashSet::new());
    assert!(catalog.list.is_empty());
    assert!(catalog.errors[0].contains("checksum mismatch"), "{:?}", catalog.errors);
    std::fs::remove_dir_all(&root).unwrap();
}
