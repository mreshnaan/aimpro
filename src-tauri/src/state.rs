//! Shared application state, used by the local server and the Tauri commands.

use crate::backups::Backups;
use crate::catalog::Catalog;
use crate::paths::Paths;
use crate::server::files::{Injections, SiteMeta};
use crate::settings::{SettingsFile, ShellSettings};
use crate::studio::Studio;
use std::sync::{Arc, Mutex};

pub struct AppState {
    pub paths: Paths,
    pub port: u16,
    pub catalog: Catalog,
    pub studio: Studio,
    pub backups: Backups,
    pub meta: SiteMeta,
    /// HTML fragments built into game pages (loaded after startup backups).
    pub inject: Injections,
    pub settings_file: SettingsFile,
    pub settings: Mutex<ShellSettings>,
    /// VSync as Chromium was started with (a change applies after a restart).
    pub vsync_at_start: bool,
}

pub type SharedState = Arc<AppState>;

impl AppState {
    pub fn new(paths: Paths, port: u16) -> Self {
        let settings_file = SettingsFile::new(&paths.user_data);
        let settings = settings_file.load();
        Self {
            port,
            catalog: Catalog::load(&paths),
            studio: Studio::new(&paths.user_data),
            backups: Backups::new(&paths),
            meta: SiteMeta::load(&paths.site_meta),
            inject: Injections::default(),
            vsync_at_start: settings.vsync,
            settings: Mutex::new(settings),
            settings_file,
            paths,
        }
    }

    /// `http://localhost:<port>`: the game's origin (its storage is keyed by it).
    pub fn origin(&self) -> String {
        format!("http://localhost:{}", self.port)
    }

    pub fn save_vsync(&self, on: bool) -> std::io::Result<()> {
        let mut settings = self.settings.lock().map_err(|_| std::io::Error::other("settings poisoned"))?;
        settings.vsync = on;
        self.settings_file.save(&settings)
    }

    pub fn vsync_saved(&self) -> bool {
        self.settings.lock().map_or(self.vsync_at_start, |s| s.vsync)
    }
}
