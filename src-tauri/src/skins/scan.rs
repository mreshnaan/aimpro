//! The installed skin folders, checked, as the catalog the Collection and the engine share (port of upstream
//! `readSkin` / `scan` in `app/custom-skins.js`). Folder skins are data only: no scripts, no native plug-ins.

use super::features;
use super::files::{check, read_json, safe_part};
use super::pack::check_pack;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub const WEAPONS: [&str; 21] = [
    "classic", "shorty", "frenzy", "ghost", "bandit", "sheriff", "stinger", "spectre", "bucky", "judge", "bulldog",
    "guardian", "warden", "phantom", "vandal", "marshal", "outlaw", "operator", "ares", "odin", "melee",
];
const MAX_SKINS: usize = 256;

/// What the Collection and the engine get: the skins that passed, and why others did not.
#[derive(Default)]
pub struct Catalog {
    pub list: Vec<Value>,
    pub errors: Vec<String>,
    pub warnings: Vec<Value>,
    thumbs: HashMap<String, PathBuf>,
    root: PathBuf,
    engine_list: String,
}

impl Catalog {
    /// `/aim-ui/collection/<weapon>--<id>.png` → the skin's own thumbnail.
    pub fn thumbnail(&self, url: &str) -> Option<&PathBuf> {
        self.thumbs.get(url)
    }

    /// The engine reads the skin folder and the accepted skins (`id:weapon:features`) at start.
    pub fn env(&self) -> Vec<(String, String)> {
        vec![
            ("AIMVAL_SKIN_ROOT".into(), self.root.to_string_lossy().into_owned()),
            ("AIMVAL_SKIN_LIST".into(), self.engine_list.clone()),
        ]
    }
}

/// One accepted skin (or colour variant).
pub(super) struct Skin {
    pub id: String,
    weapon: String,
    name: String,
    flags: String,
    thumbnail: Option<PathBuf>,
    family: Option<String>,
    variant: Option<String>,
    swatch: Option<String>,
    manifest: Value,
    blobs: HashSet<String>,
}

/// `[a-z0-9][a-z0-9_-]{0,63}` (variant ids, `<skin>--<colour>`, pass this too).
fn id_ok(id: &str) -> bool {
    let b = id.as_bytes();
    (1..=64).contains(&b.len()) && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-'))
}

/// A display text: trimmed non-empty, at most `max` characters, no markup or control characters.
pub(super) fn label_ok(value: Option<&Value>, max: usize) -> bool {
    value.and_then(Value::as_str).is_some_and(|s| {
        !s.trim().is_empty() && s.encode_utf16().count() <= max && !s.chars().any(|c| "<>&\"\\".contains(c) || c < ' ')
    })
}

fn swatch_ok(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// A file inside a skin folder: safe path parts, no links, a non-empty file of at most `limit` bytes.
pub(super) fn skin_file(dir: &Path, rel: &str, limit: u64) -> Result<PathBuf, String> {
    let mut path = dir.to_path_buf();
    for part in rel.split('/') {
        check(safe_part(part), "unsafe file path")?;
        path.push(part);
        let meta = std::fs::symlink_metadata(&path).map_err(|_| format!("invalid file: {rel}"))?;
        check(!meta.file_type().is_symlink(), format!("link rejected: {rel}"))?;
    }
    let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
    check(meta.is_file() && meta.len() > 0 && meta.len() <= limit, format!("invalid file: {rel}"))?;
    Ok(path)
}

pub fn validate_identity(manifest: &Value, base: &str) -> Result<(), String> {
    check(manifest.get("id").and_then(Value::as_str) == Some(base) && manifest.get("version") == Some(&json!(1)),
        "manifest id must match the folder and version must be 1")?;
    check(manifest.get("weapon").and_then(Value::as_str).is_some_and(|w| WEAPONS.contains(&w)), "unsupported weapon")?;
    check(label_ok(manifest.get("name"), 80), "invalid display name")
}

/// One skin folder (or, with `parent`, one of its `variants/<key>` colourways).
fn read_skin(
    root: &Path, id: &str, reserved: &HashSet<String>, warnings: &mut Vec<Value>, verified: &mut HashSet<PathBuf>,
    parent: Option<(&Skin, &str)>,
) -> Result<Skin, String> {
    let base = parent.map_or(id, |(p, _)| p.id.as_str()).to_string();
    let prefix = parent.map_or(String::new(), |(_, key)| format!("variants/{key}/"));
    check(id_ok(id) && !reserved.contains(id) && !id.starts_with("default-"), "invalid or reserved skin ID")?;
    let dir = root.join(&base);
    let manifest = match parent {
        Some((p, _)) => p.manifest.clone(),
        None => read_json(&skin_file(&dir, "manifest.json", 256 * 1024)?)?,
    };
    validate_identity(&manifest, &base)?;
    let variant = match parent {
        Some(_) => {
            let v = read_json(&skin_file(&dir, &format!("{prefix}variant.json"), 65536)?)?;
            check(v.get("version") == Some(&json!(1)) && label_ok(v.get("name"), 48), "invalid variant label or version")?;
            check(v.get("swatch").map_or(true, |s| s.as_str().is_some_and(swatch_ok)), "invalid swatch")?;
            for folder in ["audio", "ui", "viewmodel", "effects", "sight"] {
                if let Ok(meta) = std::fs::symlink_metadata(dir.join(&prefix).join(folder)) {
                    check(!meta.file_type().is_symlink() && meta.is_dir(), "unsafe variant folder")?;
                }
            }
            Some(v)
        }
        None => None,
    };
    let weapon = manifest["weapon"].as_str().unwrap_or("").to_string();
    let name = manifest["name"].as_str().unwrap_or("").to_string();
    let mut ctx = features::Ctx::new(id, &base, &weapon, dir, prefix, &manifest, variant.as_ref(), verified, warnings);
    match parent {
        None => ctx.blobs = check_pack(&ctx.checked(&format!("viewmodel/{id}.pack"), features::PACK_LIMIT)?, id, false)?,
        Some((p, _)) => {
            ctx.blobs = p.blobs.clone();
            ctx.flags.push('D');
            if ctx.has_override("viewmodel/override.pack") {
                let extra = check_pack(&ctx.checked("viewmodel/override.pack", features::PACK_LIMIT)?, &base, true)?;
                ctx.blobs.extend(extra);
                ctx.flags.push('P');
            }
        }
    }
    let thumbnail = features::all(&mut ctx);
    let (flags, blobs) = (ctx.flags, ctx.blobs);
    let family = parent.map(|_| format!("custom:{base}"));
    let variant_name = variant.as_ref().and_then(|v| v["name"].as_str()).map(str::to_string);
    let swatch = variant.as_ref().and_then(|v| v["swatch"].as_str()).map(str::to_string);
    Ok(Skin { id: id.to_string(), weapon, name, flags, thumbnail, family, variant: variant_name, swatch, manifest, blobs })
}

/// Folders sorted by name (shortcut: byte order; upstream's localeCompare orders `-` differently, display only).
fn folders(dir: &Path) -> Result<Vec<std::fs::DirEntry>, String> {
    let mut list: Vec<_> = std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten().collect();
    list.sort_by_key(std::fs::DirEntry::file_name);
    Ok(list)
}

/// Every skin under `root`. `reserved`: ids of the game's own skins, which a folder may not take.
pub fn scan(root: &Path, reserved: &HashSet<String>) -> Catalog {
    let (mut skins, mut errors, mut warnings) = (Vec::<Skin>::new(), Vec::new(), Vec::new());
    let mut verified: Vec<HashSet<PathBuf>> = Vec::new();
    let top = std::fs::create_dir_all(root).map_err(|e| e.to_string()).and_then(|()| {
        let meta = std::fs::symlink_metadata(root).map_err(|e| e.to_string())?;
        check(!meta.file_type().is_symlink(), "CustomSkins must be a real directory")?;
        folders(root)
    });
    match top {
        Err(e) => errors.push(e),
        Ok(list) => {
            for entry in list {
                let Ok(kind) = entry.file_type() else { continue };
                if !kind.is_dir() && !kind.is_symlink() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().into_owned();
                let mut seen = HashSet::new();
                let read = check(!kind.is_symlink(), "package links are unsupported")
                    .and_then(|()| check(skins.len() < MAX_SKINS, "catalog full"))
                    .and_then(|()| read_skin(root, &name, reserved, &mut warnings, &mut seen, None));
                match read {
                    Ok(skin) => {
                        skins.push(skin);
                        verified.push(seen);
                    }
                    Err(e) => errors.push(format!("{name}: {e}")),
                }
            }
        }
    }
    let mut used: HashSet<String> = reserved.iter().cloned().chain(skins.iter().map(|s| s.id.clone())).collect();
    for index in 0..skins.len() {
        add_variants(root, index, &mut skins, &mut verified, &mut used, &mut warnings);
    }
    catalog(root, skins, errors, warnings)
}

fn add_variants(
    root: &Path, index: usize, skins: &mut Vec<Skin>, verified: &mut [HashSet<PathBuf>], used: &mut HashSet<String>,
    warnings: &mut Vec<Value>,
) {
    let parent_id = skins[index].id.clone();
    let dir = root.join(&parent_id).join("variants");
    let Ok(meta) = std::fs::symlink_metadata(&dir) else { return };
    let warn = |warnings: &mut Vec<Value>, reason: String| warnings.push(json!({ "id": parent_id, "feature": "variants", "reason": reason }));
    if meta.file_type().is_symlink() {
        return warn(warnings, "variant root must be a real folder".into());
    }
    let Ok(list) = folders(&dir) else { return };
    for entry in list {
        if skins.len() >= MAX_SKINS {
            warn(warnings, "catalog full".into());
            break;
        }
        let Ok(kind) = entry.file_type() else { continue };
        if !kind.is_dir() && !kind.is_symlink() {
            continue;
        }
        let key = entry.file_name().to_string_lossy().into_owned();
        let id = format!("{parent_id}--{key}");
        let read = check(kind.is_dir() && !kind.is_symlink() && id_ok(&key) && !key.contains("--") && key != "standard", "invalid variant folder")
            .and_then(|()| read_skin(root, &id, used, warnings, &mut verified[index], Some((&skins[index], &key))));
        match read {
            Ok(child) => {
                used.insert(id);
                let family = child.family.clone();
                skins.push(child);
                let parent = &mut skins[index];
                parent.family = family;
                parent.variant = Some("Standard".into());
                if let Some(color) = parent.manifest.get("swatch").and_then(Value::as_str).filter(|c| swatch_ok(c)) {
                    parent.swatch = Some(color.to_string());
                }
            }
            Err(e) => warn(warnings, format!("{key}: {e}")),
        }
    }
}

fn catalog(root: &Path, skins: Vec<Skin>, errors: Vec<String>, warnings: Vec<Value>) -> Catalog {
    let list = skins.iter().map(|s| {
        let mut item = json!({ "id": s.id, "weapon": s.weapon, "name": s.name, "hasPreview": s.thumbnail.is_some() });
        if let Some(family) = &s.family {
            item["family"] = family.clone().into();
            item["variant"] = s.variant.clone().into();
            if let Some(swatch) = &s.swatch {
                item["swatch"] = swatch.clone().into();
            }
        }
        item
    }).collect();
    let thumbs = skins.iter()
        .filter_map(|s| Some((format!("/aim-ui/collection/{}--{}.png", s.weapon, s.id), s.thumbnail.clone()?)))
        .collect();
    let engine_list = skins.iter().map(|s| format!("{}:{}:{}", s.id, s.weapon, s.flags)).collect::<Vec<_>>().join(";");
    Catalog { list, errors, warnings, thumbs, root: root.to_path_buf(), engine_list }
}

#[cfg(test)]
#[path = "tests/scan.rs"]
mod tests;
