use super::Skins;

#[test]
fn reserved_ids_cover_weapons_collection_and_engine_packs() {
    let dir = std::env::temp_dir().join(format!("aimpro-skins-reserved-{}", std::process::id()));
    let packs = dir.join("native/assets-local/content/viewmodels");
    std::fs::create_dir_all(&packs).unwrap();
    std::fs::write(packs.join("stock-pack.pack"), b"").unwrap();
    std::fs::write(dir.join("collection-ids.json"), r#"["arcane-sheriff"]"#).unwrap();
    std::fs::write(dir.join("native/files.json"), r#"[{"path":"assets-local/content/viewmodels/later-pack.pack"}]"#).unwrap();
    let reserved = Skins::new(&dir, dir.join("native"), &dir).reserved();
    for id in ["vandal", "default", "arcane-sheriff", "stock-pack", "later-pack"] {
        assert!(reserved.contains(id), "{id} should be reserved");
    }
    assert!(!reserved.contains("my-own-skin"));
    std::fs::remove_dir_all(&dir).unwrap();
}
