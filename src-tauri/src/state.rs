//! Shared application state, used by the local server and the Tauri commands.

use crate::backups::Backups;
use crate::catalog::Catalog;
use crate::native::Native;
use crate::paths::Paths;
use crate::server::files::{Injections, SiteMeta};
use crate::settings::{SettingsFile, ShellSettings};
use crate::skins::Skins;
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
    pub native: Native,
    pub skins: Skins,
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
            settings: Mutex::new(settings),
            native: Native::new(paths.native.clone(), paths.web().to_path_buf(), &paths.user_data),
            skins: Skins::new(paths.native.parent().unwrap_or(&paths.native), paths.native.clone(), &paths.inject),
            settings_file,
            paths,
        }
    }

    /// `http://localhost:<port>`: the game's origin (its storage is keyed by it).
    pub fn origin(&self) -> String {
        format!("http://localhost:{}", self.port)
    }

    pub fn display_mode(&self) -> u8 {
        self.settings.lock().map_or(crate::settings::WINDOWED_FULLSCREEN, |s| s.display_mode())
    }

    pub fn save_display_mode(&self, mode: u8) -> std::io::Result<()> {
        let mut settings = self.settings.lock().map_err(|_| std::io::Error::other("settings poisoned"))?;
        settings.display_mode = Some(mode);
        self.settings_file.save(&settings)
    }
}
