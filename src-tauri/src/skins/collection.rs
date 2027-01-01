//! What the Collection asks of the skin library: the downloadable skins, their pictures, and downloads and
//! deletes (port of `createLibrary` in upstream `app/skin-updates.js`). Catalog traffic starts only when the
//! player opens the Collection, and never downloads packs or audio until a skin is picked.

use super::features::png_ok;
use super::files::{check, valid_id};
use super::github::{self, Row, Snapshot};
use super::library::{thumbnail, too_new, Gate, Library, Progress};
use super::scan::validate_identity;
use super::store::Store;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

const BROWSE_WAIT: Duration = Duration::from_secs(14);
const CHANGE_WAIT: Duration = Duration::from_secs(180);

impl Library {
    fn busy(&self) -> bool {
        self.task.lock().map_or(true, |t| t.is_some())
    }

    /// `{ managed, available, offline?, incomplete? }`: the player's downloaded skins and the ones to download.
    pub async fn browse(&self, store: &Store, installed: &[Value], retry: bool) -> Result<Value, String> {
        check(!self.busy(), "A skin change is in progress.")?;
        let managed: Vec<Value> = installed.iter()
            .filter_map(|s| s["id"].as_str())
            .filter(|id| valid_id(id) && !store.reserved.contains(*id))
            .filter_map(|id| store.owned(&store.root.join(id)).filter(|r| r.id == id).map(|r| json!({ "id": id, "bytes": r.bytes })))
            .collect();
        let mut remote = self.remote.lock().await;
        if remote.is_none() || retry {
            match tokio::time::timeout(BROWSE_WAIT, github::snapshot(&mut |_| {})).await {
                Ok(Ok(fresh)) => {
                    self.offers.lock().map_err(|_| "poisoned")?.clear();
                    self.manifests.lock().map_err(|_| "poisoned")?.clear();
                    *remote = Some(Arc::new(fresh));
                }
                _ => return Ok(json!({ "managed": managed, "available": [], "offline": true })),
            }
        }
        let remote = remote.clone().ok_or("no catalog")?;
        let rows: Vec<&Row> = remote.rows.iter()
            .filter(|r| !store.reserved.contains(&r.id) && std::fs::symlink_metadata(store.root.join(&r.id)).is_err())
            .collect();
        let mut incomplete = false;
        let mut available = Vec::new();
        for row in rows {
            let known = self.offers.lock().ok().and_then(|o| o.get(&row.id).cloned());
            let offer = match known {
                Some(offer) => Some(offer),
                None => match tokio::time::timeout(BROWSE_WAIT, self.describe(&remote, row)).await {
                    Ok(Ok(offer)) => offer,
                    _ => { incomplete = true; None }
                },
            };
            if let Some(offer) = offer.filter(|o| !o.is_null()) {
                self.offers.lock().map_err(|_| "poisoned")?.insert(row.id.clone(), offer.clone());
                available.push(offer);
            }
        }
        Ok(json!({ "managed": managed, "available": available, "incomplete": incomplete }))
    }

    /// One downloadable skin as the Collection shows it (`Value::Null` when it needs a newer game).
    async fn describe(&self, remote: &Snapshot, row: &Row) -> Result<Option<Value>, String> {
        let file = row.files.iter().find(|f| f.rel == "manifest.json").ok_or("Missing skin manifest")?;
        let data = remote.read(&row.id, file, &|_| {}).await?;
        let manifest: Value = serde_json::from_slice(String::from_utf8_lossy(&data).trim_start_matches('\u{feff}').as_bytes())
            .map_err(|e| e.to_string())?;
        validate_identity(&manifest, &row.id)?;
        if too_new(&manifest)? {
            return Ok(Some(Value::Null));
        }
        self.manifests.lock().map_err(|_| "poisoned")?.insert(file.oid.clone(), data);
        let variants = row.files.iter().filter(|f| f.rel.starts_with("variants/") && f.rel.ends_with("/variant.json") && f.rel.matches('/').count() == 2).count();
        Ok(Some(json!({
            "id": row.id, "weapon": manifest["weapon"], "name": manifest["name"], "bytes": row.bytes,
            "variants": variants, "hasPreview": thumbnail(row).is_some(), "tree": row.tree,
        })))
    }

    /// The picture of a downloadable skin (a checked PNG), or `None`.
    pub async fn preview(&self, id: &str) -> Result<Option<Vec<u8>>, String> {
        let offered = self.offers.lock().map_err(|_| "poisoned")?.contains_key(id);
        let remote = self.remote.lock().await.clone();
        let Some((remote, row)) = remote.filter(|_| offered).and_then(|r| r.rows.iter().find(|x| x.id == id).cloned().map(|row| (r, row))) else {
            return Ok(None);
        };
        let Some(file) = thumbnail(&row) else { return Ok(None) };
        let data = tokio::time::timeout(Duration::from_secs(12), remote.read(id, file, &|_| {})).await.map_err(|_| "timed out")??;
        check(png_ok(&data), "invalid thumbnail")?;
        Ok(Some(data))
    }

    /// `download` or `delete` one skin. `count`: skins in the catalog now; `gate` stops it while a round runs.
    pub async fn change(&self, store: &Store, action: &str, id: &str, count: usize, progress: &Progress, gate: &Gate)
        -> Result<(), String> {
        check(valid_id(id) && !store.reserved.contains(id), "Invalid skin ID")?;
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut task = self.task.lock().map_err(|_| "poisoned")?;
            check(task.is_none(), "Wait for the current skin operation to finish.")?;
            *task = Some((id.to_string(), cancel.clone()));
        }
        let result = self.run_change(store, action, id, count, progress, gate, &cancel).await;
        if let Ok(mut task) = self.task.lock() {
            *task = None;
        }
        result
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_change(&self, store: &Store, action: &str, id: &str, count: usize, progress: &Progress, gate: &Gate,
        cancel: &AtomicBool) -> Result<(), String> {
        let _ = store.remove_work_dir(&store.incoming());
        check(std::fs::symlink_metadata(store.previous()).is_err() && std::fs::symlink_metadata(store.incoming()).is_err(),
            "Restart AimPro to recover a pending skin change.")?;
        gate()?;
        if action == "delete" {
            return store.remove_installed(id, gate);
        }
        let remote = self.remote.lock().await.clone();
        let offered = self.offers.lock().map_err(|_| "poisoned")?.contains_key(id);
        let row = remote.as_ref().filter(|_| offered).and_then(|r| r.rows.iter().find(|x| x.id == id));
        let (Some(remote), Some(row)) = (remote.as_ref(), row) else { return Err("Skin is unavailable or already installed.".into()) };
        check(action == "download" && std::fs::symlink_metadata(store.root.join(id)).is_err(), "Skin is unavailable or already installed.")?;
        let install = self.install(store, remote, row, cancel, progress, Some((count, gate)));
        let status = tokio::time::timeout(CHANGE_WAIT, install).await.map_err(|_| "The skin download timed out")??;
        check(status == "installed", "Skin folder changed or requires a newer app.")
    }

    pub fn cancel(&self, id: &str) {
        if let Some((_, cancel)) = self.task.lock().ok().and_then(|t| t.clone()).filter(|(task, _)| task == id) {
            cancel.store(true, Ordering::Relaxed);
        }
    }
}
