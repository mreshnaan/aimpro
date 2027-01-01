//! Player data backups (port of upstream `app/backups.js`). A backup folder keeps the same layout
//! the Electron build used (`Local Storage`, `IndexedDB`, `studio-drills`, ...), so backups made by
//! either build can be imported by the other. A restore is applied at the next start, before the
//! webview opens, because WebView2 keeps its storage files open while it runs.

use crate::paths::Paths;
use crate::util::fsx::{copy_any, dir_size, remove_any};
use crate::util::json::{read_value, write_atomic};
use crate::util::time::{epoch_ms, file_stamp};
use serde_json::{json, Value};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const KEEP_LAUNCH: usize = 10;
const PENDING: &str = "restore-pending.json";
const MARKER: &str = "Local Storage";

pub struct Backups {
    root: PathBuf,
    /// `(name inside a backup, live folder or file)`.
    entries: Vec<(&'static str, PathBuf)>,
}

impl Backups {
    pub fn new(paths: &Paths) -> Self {
        let web = paths.web_profile();
        let entries = vec![
            ("Local Storage", web.join("Local Storage")),
            ("IndexedDB", web.join("IndexedDB")),
            ("WebStorage", web.join("WebStorage")),
            ("my-scenarios", paths.data_file("my-scenarios")),
            ("studio-drills", paths.data_file("studio-drills")),
            ("studio-runs", paths.data_file("studio-runs")),
            ("studio-bots", paths.data_file("studio-bots")),
            ("shell-settings.json", paths.data_file("shell-settings.json")),
        ];
        Self { root: paths.backups.clone(), entries }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn folder(&self, id: &str) -> io::Result<PathBuf> {
        let safe = !id.is_empty() && !id.contains(['/', '\\', ':']) && id != "." && id != "..";
        safe.then(|| self.root.join(id)).ok_or_else(|| io::Error::other("Unknown backup."))
    }

    /// Copies the live data (or another backup folder laid out the same way) into a new backup.
    fn snapshot(&self, sources: &[(&str, PathBuf)], reason: &str) -> io::Result<String> {
        fs::create_dir_all(&self.root)?;
        let mut id = format!("{} {reason}", file_stamp());
        for n in 2.. {
            if !self.root.join(&id).exists() { break; }
            id = format!("{} {reason} {n}", file_stamp());
        }
        let dest = self.root.join(&id);
        fs::create_dir(&dest)?;
        for (name, source) in sources.iter().filter(|(_, s)| s.exists()) {
            copy_any(source, &dest.join(name))?;
        }
        write_atomic(&dest.join("backup.json"), &json!({ "created": epoch_ms(), "reason": reason }))?;
        Ok(id)
    }

    fn live(&self) -> Vec<(&str, PathBuf)> {
        self.entries.iter().map(|(n, p)| (*n, p.clone())).collect()
    }

    fn inside(&self, folder: &Path) -> Vec<(&str, PathBuf)> {
        self.entries.iter().map(|(n, _)| (*n, folder.join(n))).collect()
    }

    pub fn create(&self, reason: &str) -> io::Result<String> {
        self.snapshot(&self.live(), reason)
    }

    /// Copies an outside backup folder into the backups as "imported".
    pub fn import(&self, folder: &Path) -> io::Result<String> {
        if !folder.join(MARKER).is_dir() {
            return Err(io::Error::other("That folder isn't an AimPro backup (no \"Local Storage\" folder inside)."));
        }
        self.snapshot(&self.inside(folder), "imported")
    }

    /// Every backup, newest first.
    pub fn list(&self) -> Vec<Value> {
        let Ok(dirs) = fs::read_dir(&self.root) else { return Vec::new() };
        let mut out: Vec<Value> = dirs.flatten()
            .filter(|e| e.path().join(MARKER).is_dir())
            .map(|e| {
                let info = read_value(&e.path().join("backup.json")).unwrap_or_default();
                json!({
                    "id": e.file_name().to_string_lossy(),
                    "created": info.get("created").and_then(Value::as_i64).unwrap_or(0),
                    "reason": info.get("reason").and_then(Value::as_str).unwrap_or("manual"),
                    "size": dir_size(&e.path()),
                })
            })
            .collect();
        out.sort_by_key(|b| std::cmp::Reverse(b["created"].as_i64().unwrap_or(0)));
        out
    }

    /// Marks a backup to be restored at the next start (the caller restarts the app).
    pub fn schedule_restore(&self, id: &str) -> io::Result<()> {
        if !self.folder(id)?.join(MARKER).is_dir() {
            return Err(io::Error::other("That backup is missing its data."));
        }
        write_atomic(&self.root.join(PENDING), &json!({ "id": id }))
    }

    /// Startup: apply a scheduled restore, back up the data, keep the last launch backups.
    pub fn on_startup(&self) {
        if let Err(error) = self.startup_steps() {
            log::warn!("backup: {error}");
        }
    }

    fn startup_steps(&self) -> io::Result<()> {
        let pending = self.root.join(PENDING);
        // The marker is removed even when damaged, so it can never stop the launch backup.
        let id = read_value(&pending).and_then(|v| v["id"].as_str().map(str::to_string));
        remove_any(&pending)?;
        if let Some(id) = id {
            let from = self.folder(&id)?;
            if from.join(MARKER).is_dir() {
                self.create("before restore")?;
                self.swap_in(&from)?;
            }
        }
        if self.entries[0].1.is_dir() {
            self.create("launch")?;
        }
        self.list().iter().filter(|b| b["reason"] == "launch").skip(KEEP_LAUNCH)
            .filter_map(|b| b["id"].as_str().and_then(|id| self.folder(id).ok()))
            .try_for_each(|dir| remove_any(&dir))
    }

    /// Replaces the live data with a backup's, undoing everything if one step fails.
    fn swap_in(&self, from: &Path) -> io::Result<()> {
        let tag = format!(".restore-{}", epoch_ms());
        let with = |p: &Path, suffix: &str| PathBuf::from(format!("{}{tag}.{suffix}", p.display()));
        let parts: Vec<(PathBuf, PathBuf)> = self.entries.iter()
            .map(|(name, live)| (from.join(name), live.clone()))
            .filter(|(source, _)| source.exists())
            .collect();
        for (source, live) in &parts {
            copy_any(source, &with(live, "new"))?;
        }
        let mut done: Vec<&PathBuf> = Vec::new();
        let result = parts.iter().try_for_each(|(_, live)| {
            if live.exists() { fs::rename(live, with(live, "old"))?; }
            fs::rename(with(live, "new"), live)?;
            done.push(live);
            Ok::<(), io::Error>(())
        });
        if let Err(error) = result {
            for live in parts.iter().map(|(_, l)| l) {
                if done.contains(&live) { let _ = fs::rename(live, with(live, "failed")); }
                if !live.exists() && with(live, "old").exists() { let _ = fs::rename(with(live, "old"), live); }
            }
            return Err(error);
        }
        parts.iter().try_for_each(|(_, live)| remove_any(&with(live, "old")))
    }
}
