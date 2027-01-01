//! Which files a skin folder may hold, and its fingerprint (port of upstream `app/skin-files.js`). Shared by the
//! GitHub download and the checks on installed folders.

use sha1::Sha1;
use sha2::{Digest, Sha256};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::io::Read;
use std::path::Path;

const MAX_SKIN: u64 = 256 * 1024 * 1024;
const MAX_INDEX: usize = 256 * 1024;
/// Marks a folder AimPro downloaded (and may update or delete); folders without it are the player's own.
pub const RECEIPT: &str = ".aimpro-managed.json";

pub fn check(ok: bool, message: impl Into<String>) -> Result<(), String> {
    if ok { Ok(()) } else { Err(message.into()) }
}

fn is_device(part: &str) -> bool {
    let lower = part.to_ascii_lowercase();
    let stem = lower.split('.').next().unwrap_or("");
    matches!(stem, "con" | "prn" | "aux" | "nul")
        || (stem.len() == 4 && (stem.starts_with("com") || stem.starts_with("lpt")) && stem.as_bytes()[3].is_ascii_digit())
}

/// `[a-z0-9][a-z0-9_-]{0,63}`, not a variant id (`--`), not `default-…`, not a Windows device name.
pub fn valid_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    (1..=64).contains(&bytes.len())
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes.iter().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
        && !id.contains("--") && !id.starts_with("default-") && !is_device(id)
}

/// One path part: `[a-z0-9_-][a-z0-9._-]*` (any case), not ending in `.`.
pub fn safe_part(part: &str) -> bool {
    let bytes = part.as_bytes();
    !bytes.is_empty() && (bytes[0].is_ascii_alphanumeric() || matches!(bytes[0], b'_' | b'-'))
        && bytes.iter().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        && !part.ends_with('.')
}

/// A file a skin may contain: its manifest, `vfx.json`, or a known kind of file in one of its folders.
pub fn safe_path(rel: &str) -> bool {
    if rel.len() > 180 || !rel.split('/').all(|p| safe_part(p) && !is_device(p)) {
        return false;
    }
    if rel == "manifest.json" || rel == "vfx.json" {
        return true;
    }
    let Some((folder, rest)) = rel.split_once('/') else { return false };
    let kind_ok = [".json", ".png", ".bin", ".hlsl", ".wav", ".pack"].iter().any(|ext| rest.len() > ext.len() && rest.ends_with(ext));
    ["audio", "effects", "ui", "viewmodel", "sight", "variants"].contains(&folder) && kind_ok
}

pub fn safe_dir(rel: &str) -> bool {
    rel.len() < 180 && safe_path(&format!("{rel}/a.json"))
}

/// The length-prefixed file index the folder fingerprint starts with.
pub fn header(files: &[(String, u64)]) -> Result<Vec<u8>, String> {
    check(!files.is_empty() && files.len() <= 2048, "Invalid file count")?;
    let mut total = 0u64;
    let mut seen = HashSet::new();
    for (rel, size) in files {
        check(safe_path(rel) && seen.insert(rel.to_ascii_lowercase()), "Invalid or duplicate skin path")?;
        total += size;
        check(*size > 0 && total <= MAX_SKIN, "Invalid file size")?;
    }
    check(seen.contains("manifest.json"), "Missing skin manifest")?;
    let index = serde_json::to_vec(files).map_err(|e| e.to_string())?;
    check(index.len() <= MAX_INDEX && total + 4 + index.len() as u64 <= MAX_SKIN, "Skin too large")?;
    let mut out = u32::try_from(index.len()).map_err(|e| e.to_string())?.to_le_bytes().to_vec();
    out.extend(index);
    Ok(out)
}

/// Every file of a skin folder (the receipt aside), sorted, refusing links and unknown files.
pub fn entries(dir: &Path) -> Result<Vec<(String, u64)>, String> {
    fn visit(base: &Path, prefix: &str, files: &mut Vec<(String, u64)>) -> Result<(), String> {
        let meta = std::fs::symlink_metadata(base).map_err(|e| e.to_string())?;
        check(meta.is_dir() && prefix.len() <= 180, "Invalid skin directory")?;
        let names: Vec<_> = std::fs::read_dir(base).map_err(|e| e.to_string())?.flatten().collect();
        check(!names.is_empty(), "Empty skin subfolder")?;
        for entry in names {
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = format!("{prefix}{name}");
            let meta = std::fs::symlink_metadata(entry.path()).map_err(|e| e.to_string())?;
            check(!meta.file_type().is_symlink(), "Links cannot be published")?;
            if rel == RECEIPT {
                check(meta.is_file(), "Invalid receipt")?;
            } else if meta.is_dir() {
                check(safe_dir(&rel), format!("Unsupported skin directory: {rel}"))?;
                visit(&entry.path(), &format!("{rel}/"), files)?;
            } else {
                check(meta.is_file() && safe_path(&rel), format!("Unsupported skin file: {rel}"))?;
                files.push((rel, meta.len()));
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    visit(dir, "", &mut files)?;
    files.sort();
    Ok(files)
}

/// A file's size, sha256 and Git blob id (compared with GitHub's tree without a separate index).
#[derive(Debug, Clone, PartialEq)]
pub struct Blob {
    pub bytes: u64,
    pub sha256: String,
    pub oid: String,
}

pub struct Tree {
    /// Fingerprint of the whole folder (the receipt records it; a changed folder is never overwritten).
    pub sha256: String,
    pub blobs: BTreeMap<String, Blob>,
}

pub fn git_oid(data: &[u8]) -> String {
    let mut git = Sha1::new();
    git.update(format!("blob {}\0", data.len()));
    git.update(data);
    hex::encode(git.finalize())
}

pub fn read_tree(dir: &Path) -> Result<Tree, String> {
    let files = entries(dir)?;
    let mut whole = Sha256::new();
    whole.update(header(&files)?);
    let mut blobs = BTreeMap::new();
    let mut block = vec![0u8; 1 << 20];
    for (rel, size) in files {
        let mut file = std::fs::File::open(dir.join(&rel)).map_err(|e| e.to_string())?;
        let (mut git, mut sha, mut bytes) = (Sha1::new(), Sha256::new(), 0u64);
        git.update(format!("blob {size}\0"));
        loop {
            let n = file.read(&mut block).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            bytes += n as u64;
            check(bytes <= size, "Skin changed during read")?;
            whole.update(&block[..n]);
            git.update(&block[..n]);
            sha.update(&block[..n]);
        }
        check(bytes == size, "Short skin file")?;
        blobs.insert(rel, Blob { bytes, sha256: hex::encode(sha.finalize()), oid: hex::encode(git.finalize()) });
    }
    Ok(Tree { sha256: hex::encode(whole.finalize()), blobs })
}

/// `x.y.z` as one comparable number.
pub fn version(text: &str) -> Result<u128, String> {
    let parts: Vec<&str> = text.split('.').collect();
    let ok = parts.len() == 3 && parts.iter().all(|p| (1..=6).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()));
    check(ok, "Invalid game version")?;
    Ok(parts.iter().fold(0u128, |v, p| v * 1_000_000 + p.parse::<u128>().unwrap_or(0)))
}

/// Every file a manifest (or variant) lists must be there with that size and sha256.
pub fn validate_manifests(dir: &Path, tree: &Tree) -> Result<(), String> {
    for (rel, info) in &tree.blobs {
        let is_variant = rel.starts_with("variants/") && rel.ends_with("/variant.json") && rel.matches('/').count() == 2;
        if rel != "manifest.json" && !is_variant {
            continue;
        }
        check(info.bytes <= 256 * 1024, "Oversized manifest")?;
        let prefix = &rel[..rel.rfind('/').map_or(0, |i| i + 1)];
        let doc = read_json(&dir.join(rel))?;
        if let Some(min) = doc.get("minAppVersion") {
            version(min.as_str().unwrap_or(""))?;
        }
        for (local, spec) in doc.get("files").and_then(Value::as_object).into_iter().flatten() {
            let file = tree.blobs.get(&format!("{prefix}{local}"));
            let ok = file.is_some_and(|f| Some(f.bytes) == spec.get("bytes").and_then(Value::as_u64)
                && Some(f.sha256.as_str()) == spec.get("sha256").and_then(Value::as_str));
            check(ok, format!("Manifest checksum mismatch: {prefix}{local}"))?;
        }
    }
    Ok(())
}

/// A JSON file (a UTF-8 BOM is allowed), with the reason when it cannot be read.
pub fn read_json(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "tests/files.rs"]
mod tests;
