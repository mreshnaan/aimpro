//! Downloading, updating and deleting skins from the GitHub snapshot (port of upstream `app/skin-updates.js`).
//! A download is staged in `.skin-updates/incoming`, checked (hashes, then the full skin check), given its
//! receipt, and only then moved into `CustomSkins`. The catalog is fetched only when the Collection opens.

use super::files::{check, read_json, read_tree, validate_manifests, version, Tree, RECEIPT};
use super::github::{self, Row, Snapshot};
use super::scan::scan;
use super::store::{move_dir, Receipt, Store};
use crate::native::ENGINE_VERSION;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// `(skin id, bytes done, bytes total)` while a skin downloads.
pub type Progress = dyn Fn(&str, u64, u64) + Send + Sync;
/// Stops a change at the last safe moment (the player started a round).
pub type Gate = dyn Fn() -> Result<(), String> + Send + Sync;

#[derive(Default)]
pub struct Library {
    pub(super) remote: tokio::sync::Mutex<Option<Arc<Snapshot>>>,
    pub(super) offers: Mutex<HashMap<String, Value>>,
    /// Manifests read while browsing, by Git blob id (a download reuses them).
    pub(super) manifests: Mutex<HashMap<String, Vec<u8>>>,
    /// The running download or delete, with its cancel switch.
    pub(super) task: Mutex<Option<(String, Arc<AtomicBool>)>>,
}

fn exists(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

pub(super) fn thumbnail(row: &Row) -> Option<&github::RemoteFile> {
    row.files.iter().find(|f| f.rel == "ui/thumbnail.png" && f.bytes <= 8 * 1024 * 1024)
}

pub(super) fn too_new(manifest: &Value) -> Result<bool, String> {
    Ok(version(manifest.get("minAppVersion").and_then(Value::as_str).unwrap_or("0.0.0"))? > version(ENGINE_VERSION)?)
}

impl Library {
    #[allow(clippy::too_many_arguments)]
    async fn stage(&self, store: &Store, remote: &Snapshot, row: &Row, original: Option<&Tree>, staged: &Path,
        cancel: &AtomicBool, progress: &Progress) -> Result<Option<String>, String> {
        let target = store.root.join(&row.id);
        let (done, last) = (AtomicU64::new(0), AtomicU64::new(0));
        let advance = |n: u64| {
            let now = done.fetch_add(n, Ordering::Relaxed) + n;
            if now == row.bytes || now - last.load(Ordering::Relaxed) >= 524_288 {
                last.store(now, Ordering::Relaxed);
                progress(&row.id, now, row.bytes);
            }
        };
        progress(&row.id, 0, row.bytes);
        std::fs::create_dir(staged).map_err(|e| e.to_string())?;
        let mut order: Vec<&github::RemoteFile> = row.files.iter().filter(|f| f.rel == "manifest.json").collect();
        check(!order.is_empty(), "Missing skin manifest")?;
        order.extend(row.files.iter().filter(|f| f.rel != "manifest.json"));
        for (index, file) in order.into_iter().enumerate() {
            check(!cancel.load(Ordering::Relaxed), "cancelled")?;
            let out = staged.join(&file.rel);
            if let Some(dir) = out.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            if original.and_then(|t| t.blobs.get(&file.rel)).is_some_and(|b| b.oid == file.oid) {
                // Unchanged files come from the live folder (an independent copy, so edits there cannot leak in).
                std::fs::copy(target.join(&file.rel), &out).map_err(|e| e.to_string())?;
                advance(file.bytes);
            } else {
                let cached = self.manifests.lock().ok().and_then(|m| m.get(&file.oid).cloned()).filter(|_| file.rel == "manifest.json");
                let data = match cached {
                    Some(data) => { advance(data.len() as u64); data }
                    None => remote.read(&row.id, file, &advance).await?,
                };
                std::fs::OpenOptions::new().write(true).create_new(true).open(&out)
                    .and_then(|mut f| std::io::Write::write_all(&mut f, &data)).map_err(|e| e.to_string())?;
            }
            if index == 0 {
                let manifest = read_json(&staged.join("manifest.json"))?;
                check(manifest.get("id").and_then(Value::as_str) == Some(row.id.as_str()) && manifest.get("version") == Some(&json!(1)),
                    "Wrong skin manifest")?;
                if too_new(&manifest)? {
                    return Ok(None);
                }
            }
        }
        let tree = read_tree(staged)?;
        check(tree.blobs.len() == row.files.len() && row.files.iter().all(|f| tree.blobs.get(&f.rel).is_some_and(|b| b.oid == f.oid)),
            "Staging changed during sync")?;
        validate_manifests(staged, &tree)?;
        Ok(Some(tree.sha256))
    }

    /// Installs or updates one skin. `request` (a Collection download: skins in the catalog now, and the gate)
    /// installs a new skin; without it only skins AimPro downloaded before are updated.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn install(&self, store: &Store, remote: &Snapshot, row: &Row, cancel: &AtomicBool, progress: &Progress,
        request: Option<(usize, &Gate)>) -> Result<&'static str, String> {
        if store.reserved.contains(&row.id) {
            return Ok("reserved");
        }
        let target = store.root.join(&row.id);
        let old = store.owned(&target);
        if exists(&target) && old.as_ref().map_or(true, |r| r.id != row.id) {
            return Ok("manual");
        }
        match (&old, request.is_some()) {
            (None, false) => return Ok("available"),
            (Some(_), true) => return Ok("current"),
            (Some(o), _) if o.tree == row.tree => return Ok("current"),
            // GitHub can briefly answer with an older commit after a push.
            (Some(o), _) if o.prior.contains(&remote.commit) => return Ok("older"),
            _ => {}
        }
        let original = match &old {
            Some(o) => match read_tree(&target) {
                Ok(tree) if tree.sha256 == o.sha256 => Some(tree),
                _ => return Ok("modified"),
            },
            None => None,
        };
        let (incoming, staged) = (store.incoming(), store.incoming().join(&row.id));
        std::fs::create_dir_all(&incoming).map_err(|e| e.to_string())?;
        let result = self.commit(store, remote, row, old, original, &staged, cancel, progress, request).await;
        let _ = store.remove_work_dir(&incoming);
        result
    }

    #[allow(clippy::too_many_arguments)]
    async fn commit(&self, store: &Store, remote: &Snapshot, row: &Row, old: Option<Receipt>, original: Option<Tree>,
        staged: &Path, cancel: &AtomicBool, progress: &Progress, request: Option<(usize, &Gate)>) -> Result<&'static str, String> {
        let Some(sha256) = self.stage(store, remote, row, original.as_ref(), staged, cancel, progress).await? else {
            return Ok("incompatible");
        };
        let candidate = scan(&store.incoming(), &store.reserved);
        let first_problem = candidate.errors.first().cloned().or_else(|| candidate.warnings.first().map(|w| w["reason"].to_string()));
        check(first_problem.is_none() && candidate.list.first().and_then(|s| s["id"].as_str()) == Some(row.id.as_str()),
            format!("Skin validation failed: {}", first_problem.unwrap_or_else(|| row.id.clone())))?;
        if let Some((count, _)) = request {
            check(count + candidate.list.len() <= 256, "Collection is full. Delete another skin first.")?;
        }
        let prior = old.as_ref().map_or(Vec::new(), |o| std::iter::once(o.commit.clone()).chain(o.prior.clone()).take(8).collect());
        let record = Receipt { owner: store.owner.clone(), id: row.id.clone(), tree: row.tree.clone(), bytes: row.bytes,
            commit: remote.commit.clone(), prior, revision: old.as_ref().map_or(0, |o| o.revision) + 1, sha256 };
        std::fs::write(staged.join(RECEIPT), serde_json::to_vec(&record).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let target = store.root.join(&row.id);
        // A manual install or a local edit may have happened while the downloads ran.
        match &old {
            Some(o) if store.owned(&target).map(|r| r.sha256) != Some(o.sha256.clone()) || !Store::unchanged(&target, o) => return Ok("modified"),
            None if exists(&target) => return Ok("manual"),
            _ => {}
        }
        check(!cancel.load(Ordering::Relaxed), "cancelled")?;
        let gate = || request.map_or(Ok(()), |(_, g)| g());
        gate()?;
        check(!exists(&store.previous()), "Unresolved skin backup")?;
        if old.is_some() {
            move_dir(&target, &store.previous(), &|| Ok(()))?;
        }
        if let Err(error) = move_dir(staged, &target, &|| if old.is_some() { Ok(()) } else { gate() }) {
            if old.is_some() && !exists(&target) {
                let _ = std::fs::rename(store.previous(), &target);
            }
            return Err(error);
        }
        if old.is_some() {
            store.remove_work_dir(&store.previous())?;
        }
        Ok(if old.is_some() { "updated" } else { "installed" })
    }

    /// At start: brings every skin AimPro downloaded up to date (a player's own folders are never touched).
    pub async fn update_installed(&self, store: &Store) -> Vec<String> {
        let mut errors = Vec::new();
        let any_owned = std::fs::read_dir(&store.root).is_ok_and(|d| d.flatten().any(|e| store.owned(&e.path()).is_some()));
        if !any_owned {
            return errors;
        }
        let remote = match github::snapshot(&mut |e| errors.push(e)).await {
            Ok(remote) => Arc::new(remote),
            Err(error) => { errors.push(error); return errors; }
        };
        let never = AtomicBool::new(false);
        for row in &remote.rows {
            match self.install(store, &remote, row, &never, &|_, _, _| {}, None).await {
                Ok(status @ ("updated" | "modified" | "incompatible")) => log::info!("skin {}: {status}", row.id),
                Ok(_) => {}
                Err(error) => {
                    errors.push(format!("{}: {error}", row.id));
                    let _ = store.recover();
                }
            }
        }
        *self.remote.lock().await = Some(remote);
        errors
    }
}
