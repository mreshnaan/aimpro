//! Upstream's release file list (`openVaim-manifest.json`): every file of a release, its size and
//! sha256, and where its bytes sit inside the release's `openVaim-pack-N.bin` files (port of upstream
//! `app/patch-update.js` parseManifest / groupRanges). Only the `native/` files are kept.

use serde::{Deserialize, Serialize};

/// AimPro's copy of the open-aim releases (github.com/mreshnaan/open-aim-backup, mirrored with permission).
const RELEASE: &str = "https://github.com/mreshnaan/open-aim-backup/releases/download/";
/// Neighbouring files in one pack are fetched in one range when the gap between them is at most this...
const MERGE_GAP: u64 = 1 << 20;
/// ...and the range stays below this (it is held in memory until its files are checked).
const MAX_RANGE: u64 = 64 << 20;
const MAPS: &str = "assets-local/content/maps/";

/// One file: `path` is relative to the native folder (upstream's `native/` prefix removed).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub path: String,
    pub size: u64,
    pub sha256: String,
    pub tag: String,
    pub part: u32,
    pub offset: u64,
    pub length: u64,
    pub gz: bool,
}

#[derive(Deserialize)]
struct Manifest {
    format: u8,
    version: String,
    files: Vec<Entry>,
}

pub fn manifest_url(version: &str) -> String {
    format!("{RELEASE}v{version}/openVaim-manifest.json")
}

/// The map a file belongs to (`maps/<id>.map11`, `maps/<id>.doors/…`). Maps download when first played.
pub fn map_of(path: &str) -> Option<&str> {
    path.strip_prefix(MAPS)?.split(['.', '/']).next().filter(|id| !id.is_empty())
}

/// The checked `native/` entries of a manifest for `version`.
pub fn native_entries(json: &[u8], version: &str) -> Result<Vec<Entry>, String> {
    let manifest: Manifest = serde_json::from_slice(json).map_err(|e| format!("unreadable file list: {e}"))?;
    if !matches!(manifest.format, 1 | 2) || manifest.version != version {
        return Err(format!("unexpected file list (format {}, version {})", manifest.format, manifest.version));
    }
    let mut out = Vec::new();
    for mut entry in manifest.files {
        let Some(rel) = entry.path.strip_prefix("native/") else { continue };
        if !safe_relative(rel) || !valid(&entry) {
            return Err(format!("bad file list entry: {}", entry.path));
        }
        entry.path = rel.to_string();
        out.push(entry);
    }
    if out.is_empty() {
        return Err("the release has no native engine files".into());
    }
    Ok(out)
}

fn valid(e: &Entry) -> bool {
    let tag_ok = e.tag.strip_prefix('v').is_some_and(|t| {
        let parts: Vec<&str> = t.split('.').collect();
        parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    });
    let sha_ok = e.sha256.len() == 64 && e.sha256.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    tag_ok && sha_ok && (1..=50).contains(&e.part) && e.offset.checked_add(e.length).is_some()
}

/// A plain relative path: no drive, no backslash, no `..`, no characters Windows refuses.
pub fn safe_relative(rel: &str) -> bool {
    let part_ok = |p: &str| {
        !p.is_empty() && p != "." && p != ".." && !p.chars().any(|c| c < ' ' || "<>\"|?*".contains(c))
    };
    !rel.is_empty() && rel.len() < 400 && !rel.contains(['\\', ':']) && !rel.starts_with('/')
        && rel.split('/').all(part_ok)
}

/// One ranged request: bytes `start..end` of one pack, holding `files`.
#[derive(Debug)]
pub struct Range {
    pub tag: String,
    pub part: u32,
    pub start: u64,
    pub end: u64,
    pub files: Vec<Entry>,
}

impl Range {
    pub fn url(&self) -> String {
        format!("{RELEASE}{}/openVaim-pack-{}.bin", self.tag, self.part)
    }
}

/// Files that sit close together in the same pack, merged into as few requests as possible.
pub fn group_ranges(mut entries: Vec<Entry>) -> Vec<Range> {
    entries.sort_by(|a, b| (&a.tag, a.part, a.offset).cmp(&(&b.tag, b.part, b.offset)));
    let mut ranges: Vec<Range> = Vec::new();
    for e in entries {
        let (start, end) = (e.offset, e.offset + e.length);
        if let Some(cur) = ranges.last_mut() {
            if cur.tag == e.tag && cur.part == e.part && start.saturating_sub(cur.end) <= MERGE_GAP
                && end - cur.start <= MAX_RANGE
            {
                cur.end = cur.end.max(end);
                cur.files.push(e);
                continue;
            }
        }
        ranges.push(Range { tag: e.tag.clone(), part: e.part, start, end, files: vec![e] });
    }
    ranges
}

#[cfg(test)]
#[path = "tests/manifest.rs"]
mod tests;
