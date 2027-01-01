//! A skin's viewmodel pack, checked by its header and index only (port of upstream `checkPack` in
//! `app/custom-skins.js`). Pixels and payloads are skipped; the engine's reader verifies the full pack.

use super::files::check;
use std::collections::HashSet;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const ZSTD_MAGIC: u32 = 0xfd2f_b528;

struct Reader {
    file: std::fs::File,
    size: u64,
    pos: u64,
}

impl Reader {
    fn take(&mut self, n: u64) -> Result<Vec<u8>, String> {
        check(self.pos + n <= self.size, "truncated pack")?;
        let mut buf = vec![0u8; usize::try_from(n).map_err(|e| e.to_string())?];
        self.file.seek(SeekFrom::Start(self.pos)).and_then(|_| self.file.read_exact(&mut buf)).map_err(|_| "short read")?;
        self.pos += n;
        Ok(buf)
    }

    fn number(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().map_err(|_| "short read")?))
    }
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// The names of the blobs in a pack. A full pack (`partial` false) must hold the skin's model (`id`.json/.bin).
pub fn check_pack(path: &Path, id: &str, partial: bool) -> Result<HashSet<String>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    let mut r = Reader { file, size, pos: 0 };
    let header = r.take(76)?;
    let blobs = if &header[..8] == b"AIMVALZ1" {
        let (raw, n) = (u32_at(&header, 8), u64::from(u32_at(&header, 12)));
        check((84..=512 * 1024 * 1024).contains(&raw) && (2..=65536).contains(&n) && size > 20 + n,
            "invalid compressed viewmodel header")?;
        r.pos = 16;
        let names: Vec<String> = serde_json::from_slice(&r.take(n)?).map_err(|_| "invalid compressed viewmodel index or Zstandard frame")?;
        let names_ok = names.iter().all(|k| !k.is_empty() && k.len() <= 8192);
        check(names_ok && u32_at(&r.take(4)?, 0) == ZSTD_MAGIC, "invalid compressed viewmodel index or Zstandard frame")?;
        names.into_iter().collect()
    } else {
        let declared = u64::from_le_bytes(header[20..28].try_into().map_err(|_| "short read")?);
        check(&header[..8] == b"AIMVALPK" && u32_at(&header, 8) == 1 && size >= 36 && declared == size - 36
            && header[36..].iter().all(|b| *b == 0), "expected native viewmodel pack v1")?;
        let count = r.number()?;
        check((partial || count > 0) && count <= 100_000, "invalid blob count")?;
        let mut blobs = HashSet::new();
        for _ in 0..count {
            let n = r.number()?;
            check(n > 0 && n <= 8192, "bad blob name")?;
            let name = String::from_utf8_lossy(&r.take(n)?).into_owned();
            let bytes = r.number()?;
            check(bytes <= size - r.pos, "truncated blob")?;
            if bytes > 0 {
                blobs.insert(name);
            }
            r.pos += bytes;
        }
        blobs
    };
    if !partial {
        for ext in [".json", ".bin"] {
            check(blobs.contains(&format!("aim-viewmodel/{id}{ext}")), format!("missing internal model data: {id}{ext}"))?;
        }
    }
    Ok(blobs)
}

#[cfg(test)]
#[path = "tests/pack.rs"]
mod tests;
