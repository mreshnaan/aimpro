//! Where everything lives: the game files (resources/web), the generated files (gen) and the player's data.

use std::path::{Path, PathBuf};

/// Folders the app reads from and writes to. Built once at startup.
#[derive(Debug, Clone)]
pub struct Paths {
    /// `resources/web/base`: the original site files (bottom layer).
    pub base: PathBuf,
    /// `resources/web/site`: upstream's rebuilt game files, served over `base`.
    pub site: PathBuf,
    /// `resources/web/studio`: the Creator, served at `/studio/`.
    pub studio: PathBuf,
    /// `resources/web/site_meta.json`: per-URL MIME types and headers.
    pub site_meta: PathBuf,
    /// `resources/web/training-set.json`: bundled drills.
    pub training_set: PathBuf,
    /// `gen/overlay`: patched bundles, served ahead of `site` and `base`.
    pub overlay: PathBuf,
    /// `gen/inject`: HTML fragments built into game pages.
    pub inject: PathBuf,
    /// `gen/lang`: language packs served at `/_aim_lang/`.
    pub lang: PathBuf,
    /// The player's data folder (also the WebView2 user-data folder).
    pub user_data: PathBuf,
    /// Backups of the player's data.
    pub backups: PathBuf,
    /// The optional native engine (local app data: too big for a roaming profile).
    pub native: PathBuf,
}

impl Paths {
    pub fn new(root: &Path, user_data: PathBuf, app_data_parent: &Path, local_data: &Path) -> Self {
        let web = root.join("resources").join("web");
        let gen = root.join("gen");
        Self {
            base: web.join("base"),
            site: web.join("site"),
            studio: web.join("studio"),
            site_meta: web.join("site_meta.json"),
            training_set: web.join("training-set.json"),
            overlay: gen.join("overlay"),
            inject: gen.join("inject"),
            lang: gen.join("lang"),
            backups: app_data_parent.join("openVaim-Tauri-Backups"),
            native: local_data.join("native"),
            user_data,
        }
    }

    /// `resources/web`: holds `site/` and `base/`.
    pub fn web(&self) -> &Path {
        self.site.parent().unwrap_or(&self.site)
    }

    /// The WebView2 profile folder (holds `Local Storage` and `IndexedDB`).
    pub fn web_profile(&self) -> PathBuf {
        self.user_data.join("EBWebView").join("Default")
    }

    /// A file directly inside the player's data folder.
    pub fn data_file(&self, name: &str) -> PathBuf {
        self.user_data.join(name)
    }

    /// Diagnostics output (frame logs, preparation errors).
    pub fn diagnostics(&self, kind: &str) -> PathBuf {
        self.user_data.join("diagnostics").join(kind)
    }
}

/// Finds the folder that holds `resources/web/` and `gen/`: `AIM_ROOT`, then the folders above the
/// executable (covers `target/release` and an install folder), then the source checkout.
pub fn find_root() -> Option<PathBuf> {
    let has_game = |dir: &Path| dir.join("resources").join("web").join("base").is_dir() && dir.join("gen").is_dir();
    if let Some(root) = std::env::var_os("AIM_ROOT").map(PathBuf::from) {
        return has_game(&root).then_some(root);
    }
    let exe = std::env::current_exe().ok()?;
    if let Some(found) = exe.ancestors().skip(1).find(|dir| has_game(dir)) {
        return Some(found.to_path_buf());
    }
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).parent()?.to_path_buf();
    has_game(&source).then_some(source)
}
