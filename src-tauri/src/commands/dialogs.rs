//! Native file pickers, shared by the commands that ask the player to choose files or folders.
//! They block until the player answers, so they are only called from async commands.

use std::path::{Path, PathBuf};
use tauri::{AppHandle, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder};

fn builder(app: &AppHandle, window: Option<&WebviewWindow>, title: &str) -> FileDialogBuilder<tauri::Wry> {
    let dialog = app.dialog().file().set_title(title);
    match window {
        Some(window) => dialog.set_parent(window),
        None => dialog,
    }
}

pub struct Picker<'a> {
    pub app: &'a AppHandle,
    pub window: Option<&'a WebviewWindow>,
}

impl Picker<'_> {
    pub fn folder(&self, title: &str) -> Option<PathBuf> {
        builder(self.app, self.window, title).blocking_pick_folder()?.into_path().ok()
    }

    pub fn file(&self, title: &str, filter: (&str, &[&str])) -> Option<PathBuf> {
        builder(self.app, self.window, title).add_filter(filter.0, filter.1).blocking_pick_file()?.into_path().ok()
    }

    pub fn files(&self, title: &str, filter: (&str, &[&str]), start: Option<&Path>) -> Option<Vec<PathBuf>> {
        let mut dialog = builder(self.app, self.window, title).add_filter(filter.0, filter.1);
        if let Some(start) = start.filter(|dir| dir.is_dir()) {
            dialog = dialog.set_directory(start);
        }
        let picked = dialog.blocking_pick_files()?;
        Some(picked.into_iter().filter_map(|file| file.into_path().ok()).collect())
    }
}
