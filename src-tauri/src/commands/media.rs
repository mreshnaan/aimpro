//! Player files: a custom hit sound, and VALORANT settings files to import.

use super::dialogs::Picker;
use crate::error::{cmd_err, CmdResult};
use crate::state::SharedState;
use crate::util::json::{read_value, write_atomic};
use base64::Engine;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, State, WebviewWindow};

const SOUND_TYPES: [&str; 3] = ["ogg", "mp3", "wav"];
const MAX_SOUND: u64 = 1024 * 1024;
const VALORANT_FILES: [&str; 3] = ["riotusersettings.ini", "gameusersettings.ini", "backupkeybinds.json"];
const MAX_SETTINGS: u64 = 2 * 1024 * 1024;

fn sound_dir(state: &SharedState) -> PathBuf {
    state.paths.data_file("custom-sounds")
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Copies the player's own hit sound into the data folder, so moving the original is harmless.
#[tauri::command]
pub async fn hitsound_pick(app: AppHandle, window: WebviewWindow, state: State<'_, SharedState>) -> CmdResult<Value> {
    let Some(source) = (Picker { app: &app, window: Some(&window) }).file("Choose a hit sound", ("Sound files", &SOUND_TYPES)) else {
        return Ok(json!({ "canceled": true }));
    };
    let ext = source.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !SOUND_TYPES.contains(&ext.as_str()) {
        return Ok(json!({ "error": "Use an .ogg, .mp3 or .wav file" }));
    }
    let size = fs::metadata(&source).map_err(cmd_err)?.len();
    if size == 0 {
        return Ok(json!({ "error": "That file is empty" }));
    }
    if size > MAX_SOUND {
        return Ok(json!({ "error": format!("That file is {:.1} MB; the limit is 1 MB", size as f64 / 1_048_576.0) }));
    }
    let dir = sound_dir(&state);
    fs::create_dir_all(&dir).map_err(cmd_err)?;
    for old in SOUND_TYPES.map(|t| dir.join(format!("hit.{t}"))) {
        let _ = fs::remove_file(old);
    }
    let stored = format!("hit.{ext}");
    fs::copy(&source, dir.join(&stored)).map_err(cmd_err)?;
    let name = file_name(&source);
    write_atomic(&dir.join("hit.json"), &json!({ "name": name, "file": stored })).map_err(cmd_err)?;
    Ok(json!({ "name": name }))
}

/// The saved hit sound as base64, or `null`.
#[tauri::command]
pub fn hitsound_read(state: State<'_, SharedState>) -> Option<Value> {
    let dir = sound_dir(&state);
    let meta = read_value(&dir.join("hit.json"))?;
    let file = meta.get("file")?.as_str()?;
    let valid = SOUND_TYPES.iter().any(|t| file == format!("hit.{t}"));
    let bytes = fs::read(dir.join(file)).ok().filter(|b| valid && !b.is_empty() && b.len() as u64 <= MAX_SOUND)?;
    let name: String = meta.get("name").and_then(Value::as_str).unwrap_or(file).chars().take(120).collect();
    Some(json!({ "name": name, "data": base64::engine::general_purpose::STANDARD.encode(bytes) }))
}

/// Reads up to three VALORANT settings files the player picks; nothing else is read.
#[tauri::command]
pub async fn valorant_choose(app: AppHandle, window: WebviewWindow) -> CmdResult<Option<Vec<Value>>> {
    let start = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("VALORANT").join("Saved").join("Config"));
    let picker = Picker { app: &app, window: Some(&window) };
    let Some(files) = picker.files("Choose VALORANT settings from one account", ("VALORANT settings", &["ini", "json"]), start.as_deref()) else {
        return Ok(None);
    };
    if files.len() > 3 {
        return Err("Choose up to three settings files from one account.".into());
    }
    files.iter().map(|path| {
        let name = file_name(path);
        if !VALORANT_FILES.contains(&name.to_lowercase().as_str()) {
            return Err("Choose RiotUserSettings.ini, GameUserSettings.ini or BackupKeybinds.json.".to_string());
        }
        let meta = fs::metadata(path).map_err(cmd_err)?;
        if !meta.is_file() || meta.len() > MAX_SETTINGS {
            return Err("Settings files must be smaller than 2 MB.".into());
        }
        let text = fs::read_to_string(path).map_err(cmd_err)?;
        Ok(json!({ "name": name, "text": text }))
    }).collect::<CmdResult<Vec<_>>>().map(Some)
}
