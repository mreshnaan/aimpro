//! Desktop-only settings (VSync) and the server port. Chromium reads its switches only at startup,
//! so a VSync change is saved here and applied at the next launch (the game offers a restart).

use crate::util::json::{read_value, write_atomic};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const DEFAULT_PORT: u16 = 8000;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ShellSettings {
    #[serde(default)]
    pub vsync: bool,
}

/// Loads and saves `shell-settings.json`.
#[derive(Debug)]
pub struct SettingsFile {
    path: PathBuf,
}

impl SettingsFile {
    pub fn new(user_data: &Path) -> Self {
        Self { path: user_data.join("shell-settings.json") }
    }

    pub fn load(&self) -> ShellSettings {
        read_value(&self.path)
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, settings: &ShellSettings) -> std::io::Result<()> {
        write_atomic(&self.path, settings)
    }
}

/// `--port=<n>`, then `AIM_PORT`, then 8000. Settings and history are saved per port (origin).
pub fn pick_port() -> u16 {
    let valid = |text: &str| text.parse::<u16>().ok().filter(|port| *port >= 1024);
    std::env::args()
        .find_map(|arg| arg.strip_prefix("--port=").and_then(valid))
        .or_else(|| std::env::var("AIM_PORT").ok().as_deref().and_then(valid))
        .unwrap_or(DEFAULT_PORT)
}
