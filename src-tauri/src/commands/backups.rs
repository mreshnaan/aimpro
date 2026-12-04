//! Backups panel commands (window.__aimDesktop.backups).

use super::dialogs::Picker;
use crate::error::{cmd_err, CmdResult};
use crate::state::SharedState;
use crate::util::fsx::copy_dir;
use crate::util::time::file_stamp;
use serde_json::Value;
use std::time::Duration;
use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_opener::OpenerExt;

/// Restarts shortly after answering, so the page receives the reply first.
fn restart_soon(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        app.restart();
    });
}

#[tauri::command]
pub fn backups_list(state: State<'_, SharedState>) -> Vec<Value> {
    state.backups.list()
}

#[tauri::command]
pub async fn backups_create(state: State<'_, SharedState>) -> CmdResult<String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || state.backups.create("manual")).await.map_err(cmd_err)?.map_err(cmd_err)
}

#[tauri::command]
pub fn backups_restore(app: AppHandle, state: State<'_, SharedState>, id: String) -> CmdResult<()> {
    state.backups.schedule_restore(&id).map_err(cmd_err)?;
    restart_soon(app);
    Ok(())
}

#[tauri::command]
pub fn backups_open(app: AppHandle, state: State<'_, SharedState>) -> CmdResult<()> {
    std::fs::create_dir_all(state.backups.root()).map_err(cmd_err)?;
    app.opener().open_path(state.backups.root().to_string_lossy(), None::<&str>).map_err(cmd_err)
}

/// Copies a backup (or a fresh one of the live data) to a folder the player picks.
#[tauri::command]
pub async fn backups_export(app: AppHandle, window: WebviewWindow, state: State<'_, SharedState>, id: Option<String>) -> CmdResult<Option<String>> {
    let Some(target) = (Picker { app: &app, window: Some(&window) }).folder("Choose where to save the backup") else {
        return Ok(None);
    };
    let id = match id.filter(|i| !i.is_empty()) {
        Some(id) => id,
        None => state.backups.create("export").map_err(cmd_err)?,
    };
    let source = state.backups.folder(&id).map_err(cmd_err)?;
    let dest = target.join(format!("openVaim backup {}", file_stamp()));
    copy_dir(&source, &dest).map_err(cmd_err)?;
    let _ = app.opener().reveal_item_in_dir(dest.join("backup.json"));
    Ok(Some(dest.to_string_lossy().into_owned()))
}

/// Imports a backup folder (from this build or the Electron one) and restores it at restart.
#[tauri::command]
pub async fn backups_import(app: AppHandle, window: WebviewWindow, state: State<'_, SharedState>) -> CmdResult<Option<String>> {
    let Some(folder) = (Picker { app: &app, window: Some(&window) }).folder("Choose an openVaim backup folder") else {
        return Ok(None);
    };
    let id = state.backups.import(&folder).map_err(cmd_err)?;
    state.backups.schedule_restore(&id).map_err(cmd_err)?;
    restart_soon(app);
    Ok(Some(id))
}
