//! Tests for `store.rs`, kept out of the source file (docs/CODE_STANDARDS.md).

use super::*;

fn store(name: &str) -> Store {
    let base = std::env::temp_dir().join(format!("aimpro-store-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (root, work) = (base.join("CustomSkins"), base.join(".skin-updates"));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&work).unwrap();
    Store { root, work, owner: "a".repeat(48), reserved: HashSet::new() }
}

/// A downloaded skin folder with a receipt matching its content.
fn downloaded(store: &Store, at: &Path, id: &str, revision: u64) {
    std::fs::create_dir_all(at).unwrap();
    std::fs::write(at.join("manifest.json"), format!("{{\"id\":\"{id}\",\"r\":{revision}}}")).unwrap();
    let sha256 = read_tree(at).unwrap().sha256;
    let record = Receipt { owner: store.owner.clone(), id: id.into(), tree: "t".into(), bytes: 1, commit: "c".into(),
        prior: vec![], revision, sha256 };
    std::fs::write(at.join(RECEIPT), serde_json::to_vec(&record).unwrap()).unwrap();
}

#[test]
fn deletes_only_unchanged_downloaded_skins() {
    let s = store("delete");
    let ok = || Ok(());
    downloaded(&s, &s.root.join("mine"), "mine", 1);
    std::fs::create_dir_all(s.root.join("manual")).unwrap();
    assert!(s.remove_installed("manual", &ok).is_err());
    std::fs::write(s.root.join("mine/manifest.json"), "edited").unwrap();
    assert!(s.remove_installed("mine", &ok).unwrap_err().contains("kept"));
    downloaded(&s, &s.root.join("mine"), "mine", 1);
    let refuse = || Err("Finish the current round first.".to_string());
    assert!(s.remove_installed("mine", &refuse).is_err());
    assert!(s.root.join("mine").exists());
    s.remove_installed("mine", &ok).unwrap();
    assert!(!s.root.join("mine").exists() && !s.previous().exists());
    std::fs::remove_dir_all(s.root.parent().unwrap()).unwrap();
}

#[test]
fn recovers_an_interrupted_update() {
    let s = store("recover");
    downloaded(&s, &s.previous(), "mine", 1);
    assert_eq!(s.recover().unwrap().as_deref(), Some("mine")); // live copy missing: the backup goes back
    assert!(s.root.join("mine").exists() && !s.previous().exists());
    downloaded(&s, &s.previous(), "mine", 1);
    std::fs::remove_dir_all(s.root.join("mine")).unwrap();
    downloaded(&s, &s.root.join("mine"), "mine", 2);
    assert_eq!(s.recover().unwrap(), None); // the newer copy is live: the backup goes
    assert!(!s.previous().exists());
    std::fs::remove_dir_all(s.root.parent().unwrap()).unwrap();
}
