//! Desktop-only settings (display mode) and the server port. VSync is always off, as upstream
//! (video-rows-v1): an older save's `vsync` is ignored.

use crate::util::json::{read_value, write_atomic};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const DEFAULT_PORT: u16 = 8000;

/// Settings > Video > Display mode: 0 Fullscreen (exclusive in native rounds; a fullscreen window here),
/// 1 Windowed fullscreen, 2 Windowed.
pub const WINDOWED_FULLSCREEN: u8 = 1;
pub const WINDOWED: u8 = 2;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ShellSettings {
    #[serde(default, rename = "displayMode", skip_serializing_if = "Option::is_none")]
    pub display_mode: Option<u8>,
}

impl ShellSettings {
    /// The saved display mode, windowed fullscreen when none (or an unknown one) is saved.
    pub fn display_mode(&self) -> u8 {
        self.display_mode.filter(|m| *m <= WINDOWED).unwrap_or(WINDOWED_FULLSCREEN)
    }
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
