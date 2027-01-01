//! The optional native engine install, in the local (not roaming) app data folder. Install fetches the
//! engine, agents, audio and skins (~4.5 GB); each map (~300 MB) is fetched the first time it is played.
//! `files.json` keeps the release's native file list, so a map download needs no second manifest fetch.

use super::download::{self, Job};
use super::manifest::{self, map_of, Entry};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// The upstream release whose engine this build speaks to (the page files in resources/web come from it too).
/// Update together with `npm run sync-upstream` (docs/CODE_STANDARDS.md).
pub const ENGINE_VERSION: &str = "2.0.0";
const FILE_LIST: &str = "files.json";
const INSTALLED: &str = "installed.json";

pub struct Install {
    dir: PathBuf,
    busy: AtomicBool,
    /// The running download (install or map), for progress and cancel.
    job: Mutex<Option<Job>>,
    error: Mutex<Option<String>>,
}

impl Install {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, busy: AtomicBool::new(false), job: Mutex::new(None), error: Mutex::new(None) }
    }

    pub fn exe(&self) -> PathBuf {
        self.dir.join("aimval-engine.exe")
    }

    /// The engine files are all there (the marker is written once the install finished).
    pub fn installed(&self) -> bool {
        self.dir.join(INSTALLED).is_file() && self.exe().is_file()
    }

    pub fn state(&self) -> Value {
        let job = self.job.lock().ok().and_then(|j| j.clone());
        let (done, total) = job.map_or((0, 0), |j| (j.done.load(Ordering::Relaxed), j.total.load(Ordering::Relaxed)));
        let installed = self.installed();
        json!({
            "installed": installed,
            "installing": self.busy.load(Ordering::Relaxed),
            "done": done,
            "total": total,
            "error": self.error.lock().ok().and_then(|e| e.clone()),
            "diskBytes": if installed { crate::util::fsx::dir_size(&self.dir) } else { 0 },
        })
    }

    pub fn cancel(&self) {
        if let Some(job) = self.job.lock().ok().and_then(|j| j.clone()) {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Downloads the engine (everything but the maps). Resumes: finished files are kept.
    pub async fn install(&self) -> Result<(), String> {
        let result = self.run(|job| async move {
            let entries = fetch_list(&job).await?;
            write_json(&job.root.join(FILE_LIST), &entries)?;
            let core: Vec<Entry> = entries.into_iter().filter(|e| map_of(&e.path).is_none()).collect();
            download::download(&job, download::missing(&job.root, &core)).await?;
            write_json(&job.root.join(INSTALLED), &json!({ "version": ENGINE_VERSION }))
        }).await;
        if let Err(error) = &result {
            log::warn!("native engine install: {error}");
        }
        result
    }

    /// Fetches a map's files if they are not there yet; `progress(0..1)` while it runs. True when it fetched any.
    pub async fn ensure_map(&self, map: &str, progress: impl Fn(f64) + Send + Sync) -> Result<bool, String> {
        let list: Vec<Entry> = crate::util::json::read_value(&self.dir.join(FILE_LIST))
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        let wanted: Vec<Entry> = list.into_iter().filter(|e| map_of(&e.path) == Some(map)).collect();
        let todo = download::missing(&self.dir, &wanted);
        if todo.is_empty() {
            return Ok(false);
        }
        log::info!("native engine: downloading map {map} ({} files)", todo.len());
        self.run(|job| async move {
            let watch = job.clone();
            let ticker = async {
                loop {
                    let total = watch.total.load(Ordering::Relaxed).max(1);
                    progress(watch.done.load(Ordering::Relaxed) as f64 / total as f64);
                    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                }
            };
            tokio::select! { r = download::download(&job, todo) => r, () = ticker => Ok(()) }
        })
        .await
        .map(|()| true)
        .map_err(|e| format!("Could not download the map: {e}"))
    }

    /// Deletes the engine folder. Refused while a download runs (the caller stops the engine first).
    pub fn uninstall(&self) -> Result<(), String> {
        if self.busy.load(Ordering::Relaxed) {
            return Err("A download is running.".into());
        }
        match std::fs::remove_dir_all(&self.dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("Could not delete {}: {e}", self.dir.display())),
            _ => Ok(()),
        }
    }

    /// One download at a time, with its progress visible in `state()`.
    async fn run<F, Fut>(&self, work: F) -> Result<(), String>
    where
        F: FnOnce(Job) -> Fut,
        Fut: std::future::Future<Output = Result<(), String>>,
    {
        if self.busy.swap(true, Ordering::SeqCst) {
            return Err("Another download is running.".into());
        }
        let job = Job::new(self.dir.clone());
        if let Ok(mut slot) = self.job.lock() {
            *slot = Some(job.clone());
        }
        let result = work(job).await;
        if let Ok(mut error) = self.error.lock() {
            *error = result.as_ref().err().filter(|e| e.as_str() != "cancelled").cloned();
        }
        if let Ok(mut slot) = self.job.lock() {
            *slot = None;
        }
        self.busy.store(false, Ordering::SeqCst);
        result
    }
}

async fn fetch_list(job: &Job) -> Result<Vec<Entry>, String> {
    let response = job.client.get(manifest::manifest_url(ENGINE_VERSION)).send().await.map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("the engine's file list is not on GitHub ({})", response.status()));
    }
    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
    manifest::native_entries(&bytes, ENGINE_VERSION)
}

fn write_json(path: &Path, value: &impl serde::Serialize) -> Result<(), String> {
    crate::util::json::write_atomic(path, value).map_err(|e| format!("could not save {}: {e}", path.display()))
}
