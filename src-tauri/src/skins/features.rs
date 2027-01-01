//! A skin's optional parts (sounds, scope, effects, banner), each checked on its own: a broken one is dropped
//! with a warning and the skin still loads without it (port of upstream `readSkin` in `app/custom-skins.js`).
//! Each accepted part adds a letter to the skin's feature flags, which tell the engine what to load.

use super::files::{check, read_json};
use super::scan::skin_file;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};

pub(super) const MIB: u64 = 1024 * 1024;
pub const PACK_LIMIT: u64 = 512 * MIB;
pub(super) const SHADER: u64 = 262_144;
const SOUND_CUES: [&str; 6] = ["fire", "alternate", "reload", "inspect", "equip", "intro"];
const MESH_EVENTS: [&str; 7] = ["always", "idle", "equip", "inspect", "reload", "fire", "ads"];

/// One skin being read: where its files are, what its manifest promises, and what it has so far.
pub struct Ctx<'a> {
    id: &'a str,
    pub base: &'a str,
    weapon: &'a str,
    dir: PathBuf,
    prefix: String,
    manifest: &'a Value,
    variant: Option<&'a Value>,
    /// Files already hashed for this skin family (colourways share most files).
    verified: &'a mut HashSet<PathBuf>,
    warnings: &'a mut Vec<Value>,
    pub flags: String,
    pub blobs: HashSet<String>,
}

impl<'a> Ctx<'a> {
    #[allow(clippy::too_many_arguments)] // the parts of one skin, handed over once
    pub fn new(
        id: &'a str, base: &'a str, weapon: &'a str, dir: PathBuf, prefix: String, manifest: &'a Value,
        variant: Option<&'a Value>, verified: &'a mut HashSet<PathBuf>, warnings: &'a mut Vec<Value>,
    ) -> Self {
        Self { id, base, weapon, dir, prefix, manifest, variant, verified, warnings, flags: String::new(), blobs: HashSet::new() }
    }

    /// A colourway replaces this file with its own.
    pub fn has_override(&self, rel: &str) -> bool {
        self.variant.is_some() && self.dir.join(&self.prefix).join(rel).exists()
    }

    pub(super) fn exists(&self, rel: &str) -> bool {
        self.has_override(rel) || self.dir.join(rel).exists()
    }

    /// The file (the colourway's own if it has one), checked against the manifest's sha256 when listed.
    pub fn checked(&mut self, rel: &str, limit: u64) -> Result<PathBuf, String> {
        let specific = self.has_override(rel);
        let full = if specific { format!("{}{rel}", self.prefix) } else { rel.to_string() };
        let path = skin_file(&self.dir, &full, limit)?;
        let from_variant = if specific { self.variant.and_then(|v| v.pointer(&pointer(rel))) } else { None };
        let info = from_variant.or_else(|| self.manifest.pointer(&pointer(&full)));
        if let Some(info) = info {
            if !self.verified.contains(&path) {
                check(Some(file_len(&path)) == info.get("bytes").and_then(Value::as_u64)
                    && Some(sha256_file(&path)?.as_str()) == info.get("sha256").and_then(Value::as_str),
                    format!("checksum mismatch: {full}"))?;
            }
            self.verified.insert(path.clone());
        }
        Ok(path)
    }

    pub(super) fn json(&mut self, rel: &str, limit: u64) -> Result<Value, String> {
        read_json(&self.checked(rel, limit)?)
    }

    fn png(&mut self, rel: &str, limit: u64) -> Result<(), String> {
        let path = self.checked(rel, limit)?;
        check(png_ok(&std::fs::read(&path).map_err(|e| e.to_string())?), format!("invalid {rel}"))
    }

    /// Runs one optional part; a failure becomes a warning, not a rejected skin.
    pub(super) fn optional<T>(&mut self, feature: &str, part: impl FnOnce(&mut Self) -> Result<T, String>) -> Option<T> {
        match part(self) {
            Ok(value) => Some(value),
            Err(reason) => {
                self.warnings.push(json!({ "id": self.id, "feature": feature, "reason": reason }));
                None
            }
        }
    }
}

/// `files/<rel>` as a JSON pointer (paths hold `/`, which a pointer writes as `~1`).
fn pointer(rel: &str) -> String {
    format!("/files/{}", rel.replace('~', "~0").replace('/', "~1"))
}

fn file_len(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |m| m.len())
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let (mut hash, mut block) = (Sha256::new(), vec![0u8; MIB as usize]);
    loop {
        let n = file.read(&mut block).map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(hex::encode(hash.finalize()));
        }
        hash.update(&block[..n]);
    }
}

/// A PNG of at most 4096 × 4096.
pub fn png_ok(png: &[u8]) -> bool {
    png.len() >= 24 && png[..8] == [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]
        && u32::from_be_bytes([png[16], png[17], png[18], png[19]]) <= 4096
        && u32::from_be_bytes([png[20], png[21], png[22], png[23]]) <= 4096
}

pub(super) fn num(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64).filter(|n| n.is_finite())
}

fn int(v: &Value, key: &str) -> Option<i64> {
    v.get(key).and_then(Value::as_i64)
}

pub(super) fn in_range(v: Option<f64>, lo: f64, hi: f64) -> bool {
    v.is_some_and(|n| n >= lo && n <= hi)
}

/// Every optional part, in upstream's order (the flag letters keep that order). Returns the thumbnail.
pub fn all(ctx: &mut Ctx) -> Option<PathBuf> {
    let thumbnail = if ctx.exists("ui/thumbnail.png") {
        ctx.optional("thumbnail", |c| c.png("ui/thumbnail.png", 8 * MIB).and_then(|()| c.checked("ui/thumbnail.png", 8 * MIB)))
    } else {
        None
    };
    if ctx.exists("audio") {
        ctx.optional("audio", audio);
    }
    if ctx.exists("sight") {
        ctx.optional("sight", sight);
    }
    if ctx.exists("vfx.json") {
        ctx.optional("descriptor", descriptor);
    }
    if ctx.exists("effects/meshes.json") {
        ctx.optional("mesh effects", meshes);
    }
    super::effects::controller(ctx);
    thumbnail
}

fn sound_ok(name: &str, melee: bool) -> bool {
    let Some(stem) = name.strip_suffix(".wav") else { return false };
    let numbered = |prefix: &str, max: u8| {
        stem.strip_prefix(prefix).is_some_and(|n| n.len() == 1 && (b'1'..=b'0' + max).contains(&n.as_bytes()[0]))
    };
    SOUND_CUES.contains(&stem) || ["inspectintro", "inspectloop", "inspectend"].contains(&stem)
        || numbered("kill", 5) || numbered("Trn", 5) || numbered("Tail", 5)
        || (melee && (numbered("attack", 7) || stem == "heavy"))
}

fn audio(ctx: &mut Ctx) -> Result<(), String> {
    let mut cues = std::collections::BTreeSet::new();
    let own = format!("{}audio", ctx.prefix);
    for location in if own == "audio" { vec!["audio".to_string()] } else { vec!["audio".to_string(), own] } {
        let folder = ctx.dir.join(&location);
        let Ok(meta) = std::fs::symlink_metadata(&folder) else { continue };
        check(!meta.file_type().is_symlink() && meta.is_dir(), "invalid audio folder")?;
        for entry in std::fs::read_dir(&folder).map_err(|e| e.to_string())?.flatten() {
            cues.insert(entry.file_name().to_string_lossy().into_owned());
        }
    }
    let melee = ctx.weapon == "melee";
    let mut found = false;
    for name in cues.iter().filter(|n| sound_ok(n, melee)) {
        ctx.checked(&format!("audio/{name}"), 64 * MIB)?;
        found = true;
    }
    if found {
        ctx.flags.push('a');
        if ctx.exists("audio/profile.json") {
            ctx.optional("layered audio", layered_audio);
        }
    }
    Ok(())
}

fn layered_audio(ctx: &mut Ctx) -> Result<(), String> {
    let profile = ctx.json("audio/profile.json", 16384)?;
    let (fire, inspect) = (&profile["fire"], &profile["inspect"]);
    let variants = int(fire, "variants");
    let (intro, looped, stop) = (int(inspect, "introMs"), int(inspect, "loopMs"), int(inspect, "stopMs"));
    let times_ok = matches!((intro, looped, stop), (Some(i), Some(l), Some(s)) if i >= 0 && i <= l && l < s && s <= 300_000);
    let gains_ok = [num(fire, "tailGain"), num(fire, "shotGain"), num(inspect, "gain"), num(&profile, "killGain")]
        .into_iter().all(|g| in_range(g, 0.0, 2.0));
    check(profile.get("version") == Some(&json!(1)) && variants.is_some_and(|v| (1..=5).contains(&v)) && times_ok && gains_ok,
        "invalid layered audio profile")?;
    ctx.checked("audio/intro.wav", 64 * MIB)?;
    ctx.checked("audio/inspect.wav", 64 * MIB)?;
    for i in 1..=variants.unwrap_or(0) {
        for base in ["Tail", "Trn"] {
            ctx.checked(&format!("audio/{base}{i}.wav"), 64 * MIB)?;
        }
    }
    ctx.flags.push('l');
    Ok(())
}

fn sight(ctx: &mut Ctx) -> Result<(), String> {
    let spec = ctx.json("sight/sight.json", 2 * MIB)?;
    let names = spec.pointer("/device/bones/names");
    let names_ok = names.is_some_and(|n| n.as_array().is_some_and(|a| !a.is_empty()) || n.as_str().is_some_and(|s| !s.is_empty()));
    let groups = spec.pointer("/device/groups").and_then(Value::as_array);
    check(spec.get("version") == Some(&json!(1)) && spec.get("socket").and_then(Value::as_str).is_some_and(|s| !s.is_empty())
        && names_ok && groups.is_some(), "invalid sight description")?;
    ctx.checked("sight/sight.bin", 16 * MIB)?;
    let has_scope = groups.into_iter().flatten().any(|g| g.get("role").and_then(Value::as_str) == Some("scope"));
    for name in ["color", "normal", "orm", "scope"] {
        let rel = format!("sight/{name}.png");
        if (name == "scope" && !has_scope) || (!["color", "scope"].contains(&name) && !ctx.exists(&rel)) {
            continue;
        }
        ctx.png(&rel, 16 * MIB)?;
    }
    if let Some(p) = spec.get("projection").filter(|p| crate::util::json::truthy(Some(p))) {
        let sizes_ok = ["width", "height", "rate"].iter().all(|k| num(p, k).is_some_and(|n| n > 0.0));
        check(sizes_ok && num(p, "delay").is_some_and(|d| d >= 0.0), "invalid sight projection")?;
        for k in ["normal", "orm", "ao", "reticle"] {
            ctx.checked(&format!("sight/{k}.png"), 16 * MIB)?;
        }
    }
    ctx.flags.push('h');
    Ok(())
}

fn descriptor(ctx: &mut Ctx) -> Result<(), String> {
    let desc = ctx.json("vfx.json", 4 * MIB)?;
    let effects = desc.get("effects").and_then(Value::as_object);
    let levels_ok = desc.pointer("/levels/vfx").and_then(Value::as_array).is_some_and(|keys| {
        keys.iter().all(|k| k.as_str().is_some_and(|k| effects.is_some_and(|e| e.contains_key(k))))
    });
    check(desc.get("skin").is_some_and(Value::is_string) && levels_ok, "expected native levels.vfx and named effects")?;
    for ext in [".vfx.json", ".vfx.bin"] {
        check(ctx.blobs.contains(&format!("aim-viewmodel/{}{ext}", ctx.base)), format!("missing optional {ext} blob"))?;
    }
    ctx.flags.push('v');
    Ok(())
}

fn mesh_name_ok(key: &str) -> bool {
    let b = key.as_bytes();
    (1..=48).contains(&b.len()) && b[0].is_ascii_lowercase()
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-'))
}

fn meshes(ctx: &mut Ctx) -> Result<(), String> {
    let cfg = ctx.json("effects/meshes.json", 16384)?;
    let keys: Vec<&Value> = cfg.get("meshes").and_then(Value::as_array).map(|k| k.iter().collect()).unwrap_or_default();
    let unique = keys.iter().map(|k| k.to_string()).collect::<HashSet<_>>().len() == keys.len();
    check(cfg.get("version") == Some(&json!(1)) && cfg.get("meshes").is_some_and(Value::is_array)
        && (1..=16).contains(&keys.len()) && unique, "invalid mesh list")?;
    let mut total = 0u64;
    for key in keys {
        let key = key.as_str().filter(|k| mesh_name_ok(k)).ok_or("invalid mesh name")?;
        let stem = format!("effects/{key}");
        let spec = ctx.json(&format!("{stem}.json"), 16384)?;
        check(spec.get("version") == Some(&json!(1)) && spec.get("bone").and_then(Value::as_str).is_some_and(|b| !b.is_empty())
            && spec.get("event").and_then(Value::as_str).is_some_and(|e| MESH_EVENTS.contains(&e)), "invalid mesh settings")?;
        let tint_file = format!("{stem}.tint.json");
        let tint = if ctx.exists(&tint_file) { ctx.json(&tint_file, 1024)? } else { spec };
        let color_ok = tint.get("color").and_then(Value::as_array).is_some_and(|c| {
            c.len() == 4 && c.iter().enumerate().all(|(i, v)| in_range(v.as_f64(), 0.0, if i == 3 { 1.0 } else { 16.0 }))
        });
        check(color_ok, "invalid mesh color")?;
        ctx.checked(&format!("{stem}.hlsl"), SHADER)?;
        let bin = ctx.checked(&format!("{stem}.bin"), 32 * MIB)?;
        let size = file_len(&bin);
        total += size;
        check(mesh_bin_ok(&bin, size)? && total <= 64 * MIB, "invalid mesh data")?;
    }
    ctx.flags.push('g');
    Ok(())
}

/// An `AVFX` v1 mesh file whose size matches its header.
fn mesh_bin_ok(path: &Path, size: u64) -> Result<bool, String> {
    let mut h = [0u8; 24];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut h)).map_err(|_| "invalid mesh data")?;
    let at = |i: usize| u64::from(u32::from_le_bytes([h[i], h[i + 1], h[i + 2], h[i + 3]]));
    let (v, n, m, f) = (at(8), at(12), at(16), at(20));
    Ok(&h[..4] == b"AVFX" && at(4) == 1 && (1..=500_000).contains(&v) && (1..=1_500_000).contains(&n) && n % 3 == 0
        && (1..=128).contains(&m) && (1..=3601).contains(&f) && size == 24 + 32 * v + n * 4 + m * 8 + 64 * f * m)
}
