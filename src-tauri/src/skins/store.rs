//! Safe changes to the skin folder (port of the receipt, move and recovery parts of upstream
//! `app/skin-updates.js`). AimPro only replaces or deletes folders it downloaded itself (they carry its
//! receipt) and that nobody edited since; a crash between the two renames of an update is undone at start.

use super::files::{check, read_tree, valid_id, RECEIPT};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Written into every folder AimPro downloads.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Receipt {
    pub owner: String,
    pub id: String,
    pub tree: String,
    pub bytes: u64,
    pub commit: String,
    #[serde(default)]
    pub prior: Vec<String>,
    pub revision: u64,
    pub sha256: String,
}

/// The folders one AimPro profile works in.
pub struct Store {
    pub root: PathBuf,
    pub work: PathBuf,
    pub owner: String,
    pub reserved: HashSet<String>,
}

fn is_real_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
}

impl Store {
    pub fn previous(&self) -> PathBuf {
        self.work.join("previous")
    }

    pub fn incoming(&self) -> PathBuf {
        self.work.join("incoming")
    }

    /// The receipt of a folder AimPro downloaded for this profile, if it is one.
    pub fn owned(&self, dir: &Path) -> Option<Receipt> {
        if !is_real_dir(dir) {
            return None;
        }
        let file = dir.join(RECEIPT);
        let meta = std::fs::symlink_metadata(&file).ok()?;
        if !meta.is_file() || meta.len() > 4096 {
            return None;
        }
        let record: Receipt = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
        let sha_ok = record.sha256.len() == 64 && record.sha256.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        (record.owner == self.owner && valid_id(&record.id) && sha_ok).then_some(record)
    }

    /// The folder still has the content its receipt recorded.
    pub fn unchanged(dir: &Path, record: &Receipt) -> bool {
        read_tree(dir).is_ok_and(|tree| tree.sha256 == record.sha256)
    }

    /// Removes one of the two work folders (never anything else).
    pub fn remove_work_dir(&self, target: &Path) -> Result<(), String> {
        let name = target.file_name().and_then(|n| n.to_str()).unwrap_or("");
        check(target.parent() == Some(self.work.as_path()) && ["previous", "incoming"].contains(&name), "Invalid staging location")?;
        if std::fs::symlink_metadata(target).is_err() {
            return Ok(());
        }
        check(is_real_dir(target), "Invalid staging directory")?;
        std::fs::remove_dir_all(target).map_err(|e| e.to_string())
    }

    /// After a crash between "live → previous" and "incoming → live": put the right copy back.
    pub fn recover(&self) -> Result<Option<String>, String> {
        let previous = self.previous();
        if std::fs::symlink_metadata(&previous).is_err() {
            return Ok(None);
        }
        let old = self.owned(&previous).ok_or("Unrecognized previous skin. Backup retained.")?;
        let target = self.root.join(&old.id);
        if std::fs::symlink_metadata(&target).is_err() {
            std::fs::rename(&previous, &target).map_err(|e| e.to_string())?;
            return Ok(Some(old.id));
        }
        let current = self.owned(&target);
        let newer = current.is_some_and(|c| c.id == old.id && c.revision > old.revision && Self::unchanged(&target, &c));
        check(newer && Self::unchanged(&previous, &old), "Conflicting recovery files. Backup retained.")?;
        self.remove_work_dir(&previous)?;
        Ok(None)
    }

    /// Deletes a downloaded skin, unless its files were changed locally. `before_commit` may still stop it.
    pub fn remove_installed(&self, id: &str, before_commit: &dyn Fn() -> Result<(), String>) -> Result<(), String> {
        let target = self.root.join(id);
        let record = self.owned(&target).filter(|r| r.id == id && !self.reserved.contains(id))
            .ok_or("Manual skins cannot be deleted here.")?;
        let kept = "Local files changed. The skin was kept.";
        check(Self::unchanged(&target, &record), kept)?;
        before_commit()?;
        let previous = self.previous();
        check(std::fs::symlink_metadata(&previous).is_err() && self.owned(&target).is_some_and(|r| r.sha256 == record.sha256), kept)?;
        move_dir(&target, &previous, before_commit)?;
        let checked = check(Self::unchanged(&previous, &record), kept).and_then(|()| before_commit());
        match checked.and_then(|()| self.remove_work_dir(&previous)) {
            Ok(()) => Ok(()),
            Err(error) => {
                if std::fs::symlink_metadata(&target).is_err() && std::fs::symlink_metadata(&previous).is_ok() {
                    let _ = std::fs::rename(&previous, &target);
                }
                Err(error)
            }
        }
    }
}

/// Renames a folder. Antivirus scanners briefly lock fresh files, so a refused rename is retried for ~10 s.
pub fn move_dir(from: &Path, to: &Path, before: &dyn Fn() -> Result<(), String>) -> Result<(), String> {
    for attempt in 1..=13u64 {
        before()?;
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(error) if attempt < 13 && error.kind() == std::io::ErrorKind::PermissionDenied && std::fs::symlink_metadata(to).is_err() => {
                std::thread::sleep(Duration::from_millis((100 * attempt).min(1000)));
            }
            Err(error) => return Err(error.to_string()),
        }
    }
    unreachable!("the last try returns")
}

#[cfg(test)]
#[path = "tests/store.rs"]
mod tests;
