//! Window and app commands: fullscreen and display mode, quit/restart, links, diagnostics files.

use crate::error::{cmd_err, CmdResult};
use crate::settings::WINDOWED;
use crate::state::SharedState;
use crate::util::json::write_atomic;
use crate::util::time::iso_now;
use serde_json::Value;
use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_opener::OpenerExt;

const MAX_REPORT_BYTES: usize = 1024 * 1024;

#[tauri::command]
pub fn app_quit(app: AppHandle) {
    app.exit(0);
}

#[tauri::command]
pub fn app_restart(app: AppHandle) {
    app.restart();
}

/// The game's own fullscreen requests become window fullscreen, which only F11 leaves,
/// so Esc stays usable in a round. Display mode Windowed stays a window.
#[tauri::command]
pub fn set_fullscreen(state: State<'_, SharedState>, window: WebviewWindow) -> CmdResult<()> {
    if state.display_mode() != WINDOWED && !window.is_fullscreen().map_err(cmd_err)? {
        window.set_fullscreen(true).map_err(cmd_err)?;
    }
    Ok(())
}

#[tauri::command]
pub fn toggle_fullscreen(window: WebviewWindow) -> CmdResult<()> {
    let on = window.is_fullscreen().map_err(cmd_err)?;
    window.set_fullscreen(!on).map_err(cmd_err)
}

/// Settings > Video > Display mode: 0 Fullscreen, 1 Windowed fullscreen, 2 Windowed. Applied at once.
#[tauri::command]
pub fn set_display_mode(state: State<'_, SharedState>, window: WebviewWindow, mode: u8) -> CmdResult<()> {
    if mode > WINDOWED {
        return Err("Unknown display mode.".into());
    }
    if mode == state.display_mode() {
        return Ok(());
    }
    state.save_display_mode(mode).map_err(cmd_err)?;
    crate::window::apply_display_mode(&window, mode).map_err(cmd_err)
}

/// Opens a web link in the player's browser (http and https only).
#[tauri::command]
pub fn open_external(app: AppHandle, url: String) -> CmdResult<()> {
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return Err("Only web links can be opened.".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(cmd_err)
}

/// A plain file name from text the page supplied, so it can never leave the log folder.
fn file_name(text: &str) -> String {
    let clean: String = text.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '-' }).collect();
    clean.chars().take(80).collect()
}

fn write_report(state: &SharedState, kind: &str, name: &str, report: &Value) -> CmdResult<String> {
    if report.to_string().len() > MAX_REPORT_BYTES {
        return Err("Report exceeds 1 MiB".into());
    }
    let file = format!("{}.json", file_name(name));
    write_atomic(&state.paths.diagnostics(kind).join(&file), report).map_err(cmd_err)?;
    Ok(file)
}

/// Slow-frame report for the round that just ended (frame-log.js), one file per round.
#[tauri::command]
pub fn frame_log(state: State<'_, SharedState>, report: Value) -> CmdResult<()> {
    let started = report.get("startedAt").and_then(Value::as_str).map_or_else(iso_now, str::to_string);
    write_report(&state, "frame-logs", &started, &report).map(|_| ())
}

/// A drill that failed to load: the error and its stack, for diagnosis.
#[tauri::command]
pub fn preparation_error(state: State<'_, SharedState>, report: Value) -> CmdResult<Value> {
    let error = report.get("error");
    let valid = ["message", "stack"].iter().all(|k| error.and_then(|e| e.get(*k)).is_some_and(Value::is_string));
    if !valid {
        return Err("Invalid preparation error report".into());
    }
    let name = write_report(&state, "preparation-errors", &format!("{}-{}", iso_now(), crate::util::time::random_hex16()), &report)?;
    Ok(serde_json::json!({ "name": name }))
}

/// Page messages forwarded to the app log (errors and startup checks from the bridge).
#[tauri::command]
pub fn page_log(level: String, message: String) {
    let message: String = message.chars().take(2000).collect();
    match level.as_str() {
        "error" => log::error!("page: {message}"),
        "warn" => log::warn!("page: {message}"),
        _ => log::info!("page: {message}"),
    }
}
