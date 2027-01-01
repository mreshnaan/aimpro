//! The Collection's custom skin commands behind `__aimDesktop.skins` (shell/desktop-bridge.js).

use crate::error::CmdResult;
use crate::page::emit;
use crate::state::SharedState;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use tauri::ipc::Response;
use tauri::{State, WebviewWindow};

/// `{ managed, available, offline?, incomplete? }` for the Collection.
#[tauri::command]
pub async fn skins_list(state: State<'_, SharedState>, retry: bool) -> CmdResult<Value> {
    state.skins.browse(retry).await
}

/// A downloadable skin's picture as raw PNG bytes (empty when it has none).
#[tauri::command]
pub async fn skins_preview(state: State<'_, SharedState>, id: String) -> CmdResult<Response> {
    Ok(Response::new(state.skins.preview(&id).await?.unwrap_or_default()))
}

/// Downloads or deletes a skin: `{ list }`, `{ error }` or `{ cancelled }`, as the Collection expects.
#[tauri::command]
pub async fn skins_change(state: State<'_, SharedState>, window: WebviewWindow, action: String, id: String) -> CmdResult<Value> {
    if !["download", "delete"].contains(&action.as_str()) {
        return Ok(json!({ "error": "Unknown skin action." }));
    }
    let engine = state.native.engine.clone();
    let progress_window = window.clone();
    let progress = move |id: &str, done: u64, total: u64| emit(&progress_window, "skins-progress", &json!({ "id": id, "done": done, "total": total }));
    let round = engine.clone();
    let gate = move || if round.round.in_round.load(Ordering::Relaxed) { Err("Finish the current round first.".to_string()) } else { Ok(()) };
    match state.skins.change(&action, &id, &progress, &gate).await {
        Ok(list) => {
            // The engine reads the skin list when it starts: an idle one restarts with the new list.
            if engine.running() && !engine.round.in_round.load(Ordering::Relaxed) {
                let _ = tauri::async_runtime::spawn_blocking(move || engine.shutdown_blocking()).await;
            }
            Ok(json!({ "list": list }))
        }
        Err(error) if error == "cancelled" => Ok(json!({ "cancelled": true })),
        Err(error) => Ok(json!({ "error": error })),
    }
}

#[tauri::command]
pub fn skins_cancel(state: State<'_, SharedState>, id: String) {
    state.skins.cancel(&id);
}
