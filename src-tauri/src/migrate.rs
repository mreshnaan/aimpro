//! First start only: bring the player's data over from the Electron build (`%APPDATA%\AimTrainer`).
//! Both builds run Chromium storage for the same origin (`http://localhost:8000`), so settings,
//! scores and history carry over as they are. Nothing is changed in the Electron folder.

use crate::paths::Paths;
use crate::util::fsx::copy_any;
use std::path::Path;

/// Browser storage folders: Electron keeps them in its data folder, WebView2 in `EBWebView/Default`.
const WEB_DATA: [&str; 3] = ["Local Storage", "IndexedDB", "WebStorage"];
/// The Electron shell's own files, kept under the same names here.
const APP_DATA: [&str; 9] = [
    "studio-drills", "studio-runs", "studio-bots", "custom-sounds", "my-scenarios",
    "enemy-ranks.json", "drill-names.json", "lobby-hidden.json", "shell-settings.json",
];

pub fn import_electron_data(paths: &Paths, app_data_parent: &Path) {
    let profile = paths.web_profile();
    if profile.exists() {
        return; // already set up (or already imported)
    }
    let electron = ["AimTrainer", "aim-trainer"].iter()
        .map(|name| app_data_parent.join(name))
        .find(|dir| dir.join("Local Storage").is_dir());
    let Some(electron) = electron else { return };

    let web = WEB_DATA.iter().map(|n| (electron.join(n), profile.join(n)));
    let own = APP_DATA.iter().map(|n| (electron.join(n), paths.data_file(n)));
    for (from, to) in web.chain(own).filter(|(from, _)| from.exists()) {
        if let Err(error) = copy_any(&from, &to) {
            log::warn!("import {}: {error}", from.display());
        }
    }
    log::info!("imported player data from {}", electron.display());
}
