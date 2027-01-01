//! Custom weapon skins for the native engine (port of upstream `app/custom-skins.js` and `app/skin-*.js`).
//! Skins live in `CustomSkins` in the local app data folder: the player's own folders, and folders downloaded
//! from upstream's GitHub `CustomSkins` catalog in the Collection. The engine gets the checked list at start.

mod collection;
mod effects;
mod features;
mod files;
mod github;
mod library;
mod pack;
mod scan;
mod store;

use library::{Gate, Library, Progress};
use scan::{scan, Catalog, WEAPONS};
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::Duration;
use store::Store;
use tokio::sync::watch;

/// Ids the game's own skins use, which a folder may not take.
const OWN_IDS: [&str; 5] = ["default", "viewmodel", "holo-meridian", "silkleaf-fan", "orange-butterfly"];
/// Startup updates of downloaded skins get this long before the engine starts without them.
const STARTUP_WAIT: Duration = Duration::from_secs(120);

pub struct Skins {
    root: PathBuf,
    work: PathBuf,
    native: PathBuf,
    /// Skin ids in the Collection's own list (written by `npm run prepare-game`).
    collection_ids: PathBuf,
    catalog: RwLock<Catalog>,
    library: Library,
    ready: watch::Sender<bool>,
}

impl Skins {
    /// `local`: the local app data folder; `native`: the engine folder; `inject`: gen/inject.
    pub fn new(local: &Path, native: PathBuf, inject: &Path) -> Self {
        let skins = Self {
            root: local.join("CustomSkins"),
            work: local.join(".skin-updates"),
            native,
            collection_ids: inject.join("collection-ids.json"),
            catalog: RwLock::default(),
            library: Library::default(),
            ready: watch::channel(false).0,
        };
        skins.refresh();
        skins
    }

    fn reserved(&self) -> HashSet<String> {
        let mut ids: HashSet<String> = WEAPONS.iter().chain(OWN_IDS.iter()).map(|s| s.to_string()).collect();
        let listed = crate::util::json::read_value(&self.collection_ids);
        ids.extend(listed.iter().flat_map(|v| v.as_array().into_iter().flatten()).filter_map(Value::as_str).map(str::to_string));
        // The engine's stock skins: installed packs, and the ones its file list will bring.
        const PACKS: &str = "assets-local/content/viewmodels/";
        if let Ok(dir) = std::fs::read_dir(self.native.join(PACKS)) {
            ids.extend(dir.flatten().filter_map(|e| e.file_name().to_str()?.strip_suffix(".pack").map(str::to_string)));
        }
        let list = crate::util::json::read_value(&self.native.join("files.json"));
        ids.extend(list.iter().flat_map(|v| v.as_array().into_iter().flatten())
            .filter_map(|e| e["path"].as_str()?.strip_prefix(PACKS)?.strip_suffix(".pack").map(str::to_string)));
        ids
    }

    /// The profile's work folders, ready: an interrupted change undone, an owner id for receipts.
    fn open(&self) -> Result<Store, String> {
        let real_dir = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink());
        std::fs::create_dir_all(&self.root).map_err(|e| e.to_string())?;
        files::check(real_dir(&self.root), "Unsafe skin directory")?;
        if std::fs::symlink_metadata(&self.work).is_ok() {
            files::check(real_dir(&self.work), "Unsafe skin directory")?;
        }
        std::fs::create_dir_all(&self.work).map_err(|e| e.to_string())?;
        let owner_file = self.work.join("owner");
        if !owner_file.exists() {
            let empty = std::fs::read_dir(&self.work).is_ok_and(|mut d| d.next().is_none());
            files::check(empty, "Unknown staging files. Leaving them untouched.")?;
            let owner: String = (0..24).map(|_| format!("{:02x}", rand::random::<u8>())).collect();
            std::fs::write(&owner_file, owner).map_err(|e| e.to_string())?;
        }
        let owner = std::fs::read_to_string(&owner_file).map_err(|e| e.to_string())?;
        files::check(owner.len() == 48 && owner.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')), "Invalid updater ownership ID")?;
        let store = Store { root: self.root.clone(), work: self.work.clone(), owner, reserved: self.reserved() };
        if let Some(id) = store.recover()? {
            log::info!("skins: restored {id} after an interrupted change");
        }
        store.remove_work_dir(&store.incoming())?;
        Ok(store)
    }

    fn store(&self) -> Result<Store, String> {
        let owner = std::fs::read_to_string(self.work.join("owner")).map_err(|_| "Skin folder changed. Restart AimPro.")?;
        Ok(Store { root: self.root.clone(), work: self.work.clone(), owner, reserved: self.reserved() })
    }

    /// At start: undo an interrupted change and update downloaded skins, then let the engine start.
    pub async fn startup(&self) {
        match self.open() {
            Ok(store) => match tokio::time::timeout(STARTUP_WAIT, self.library.update_installed(&store)).await {
                Ok(errors) if !errors.is_empty() => log::warn!("skin updates: {errors:?}"),
                Err(_) => log::warn!("skin updates: stopped after {} s", STARTUP_WAIT.as_secs()),
                Ok(_) => {}
            },
            Err(error) => log::warn!("skins: {error}"),
        }
        self.refresh();
        self.ready.send_replace(true);
    }

    /// Waits until the startup updates are done (the engine must not start on a folder being replaced).
    pub async fn wait_ready(&self) {
        let _ = tokio::time::timeout(STARTUP_WAIT, self.ready.subscribe().wait_for(|ready| *ready)).await;
    }

    /// Scans the folder again; returns the Collection's list.
    pub fn refresh(&self) -> Value {
        let catalog = scan(&self.root, &self.reserved());
        if !catalog.errors.is_empty() {
            log::warn!("skipped skin folders: {:?}", catalog.errors);
        }
        let list = Value::from(catalog.list.clone());
        if let Ok(mut current) = self.catalog.write() {
            *current = catalog;
        }
        list
    }

    pub fn list(&self) -> Value {
        self.catalog.read().map_or(Value::Array(Vec::new()), |c| Value::from(c.list.clone()))
    }

    pub fn env(&self) -> Vec<(String, String)> {
        self.catalog.read().map(|c| c.env()).unwrap_or_default()
    }

    pub fn thumbnail(&self, url: &str) -> Option<PathBuf> {
        self.catalog.read().ok()?.thumbnail(url).cloned()
    }

    pub async fn browse(&self, retry: bool) -> Result<Value, String> {
        let installed = self.catalog.read().map(|c| c.list.clone()).unwrap_or_default();
        self.library.browse(&self.store()?, &installed, retry).await
    }

    pub async fn preview(&self, id: &str) -> Result<Option<Vec<u8>>, String> {
        self.library.preview(id).await
    }

    /// Downloads or deletes a skin; returns the new list.
    pub async fn change(&self, action: &str, id: &str, progress: &Progress, gate: &Gate) -> Result<Value, String> {
        let count = self.catalog.read().map_or(0, |c| c.list.len());
        self.library.change(&self.store()?, action, id, count, progress, gate).await?;
        Ok(self.refresh())
    }

    pub fn cancel(&self, id: &str) {
        self.library.cancel(id);
    }
}

#[cfg(test)]
#[path = "tests/skins.rs"]
mod tests;
