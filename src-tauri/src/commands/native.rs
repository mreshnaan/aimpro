//! The native engine commands behind `__aimDesktop.native` (shell/desktop-bridge.js): install and
//! uninstall, and the round calls the game's native engine slot (site/local/native-game-bridge.mjs) makes.

use crate::error::CmdResult;
use crate::native::{emit, round};
use crate::state::SharedState;
use crate::util::json::js_string_or;
use serde_json::{json, Value};
use std::time::Duration;
use tauri::{State, WebviewWindow};

/// A skin change the engine did not answer in this time counts as refused.
const SKIN_WAIT: Duration = Duration::from_secs(30);

fn outcome(result: Result<(), String>) -> Value {
    match result {
        Ok(()) => json!({ "ok": true }),
        Err(msg) => json!({ "ok": false, "msg": msg }),
    }
}

/// `available` (installed) is what Settings > Video reads to offer the Native engine.
#[tauri::command]
pub fn native_state(state: State<'_, SharedState>) -> Value {
    let native = &state.native;
    json!({
        "available": native.install.installed(),
        "running": native.engine.running(),
        "install": native.install.state(),
        "bestRuns": native.engine.round.runs.best_count(),
    })
}

/// Starts the engine early (it takes 15-25 s), so Play only waits for the map.
#[tauri::command]
pub async fn native_warm(state: State<'_, SharedState>, window: WebviewWindow) -> CmdResult<Value> {
    if !state.native.install.installed() {
        return Ok(json!({ "ok": false }));
    }
    Ok(outcome(start_engine(&state, &window).await))
}

#[tauri::command]
pub async fn native_load(
    state: State<'_, SharedState>, window: WebviewWindow, doc: Value, brief: Option<Value>, storage: Value,
) -> CmdResult<Value> {
    let engine = &state.native.engine;
    engine.round.in_round.store(true, std::sync::atomic::Ordering::Relaxed);
    let result = load(&state, &window, doc, brief.unwrap_or_else(|| json!({})), &storage).await;
    if let Err(error) = &result {
        engine.round.in_round.store(false, std::sync::atomic::Ordering::Relaxed);
        log::warn!("native load failed: {error}");
    }
    Ok(outcome(result))
}

async fn load(state: &SharedState, window: &WebviewWindow, doc: Value, brief: Value, storage: &Value) -> Result<(), String> {
    let native = &state.native;
    if !native.install.installed() {
        return Err("The native engine is not installed (Settings > Video > 3D engine).".into());
    }
    if !doc.is_object() {
        return Err("no scene".into());
    }
    let code = js_string_or(brief.get("shareCode"), "");
    let known = state.catalog.item(&code).map(|item| state.catalog.named_item(item));
    let shuffle = state.catalog.scenes.get(&code).and_then(|scene| scene.get("aimShuffle")).cloned();
    if let Some(map) = round::map_id(&doc, &brief, known.as_ref()) {
        // A map is downloaded the first time it is played; the loading screen shows the progress.
        let report = |p: f64| emit(window, &json!({ "type": "loading", "progress": p }));
        // The engine may list its maps only when it starts: one that was running before this map arrived restarts.
        if native.install.ensure_map(map, report).await? && native.engine.running() {
            let engine = native.engine.clone();
            tauri::async_runtime::spawn_blocking(move || engine.shutdown_blocking()).await.map_err(|e| e.to_string())?;
        }
    }
    start_engine(state, window).await?;
    if let Ok(mut locked) = native.engine.round.locked.lock() {
        *locked = round::locked_agent(&doc);
    }
    let stamp = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let mut message = round::load_message(doc, &brief, storage, known.as_ref(), shuffle.as_ref(), &stamp);
    if native.engine.round.take_watch() {
        watch_best(native, &code, &mut message, window);
    }
    if native.engine.send(&message) { Ok(()) } else { Err("engine not connected".into()) }
}

/// Watch: the engine plays the drill's best recorded run (as the agent it was played with) instead of a new round.
fn watch_best(native: &crate::native::Native, code: &str, message: &mut Value, window: &WebviewWindow) {
    let Some(best) = native.engine.round.runs.best(code) else {
        // Nothing recorded yet: this round plays (and records) as usual.
        emit(window, &json!({ "type": "watch-missing" }));
        return;
    };
    message["watch"] = best.file.to_string_lossy().into_owned().into();
    message["watchName"] = "Your best run".into();
    if let Some(agent) = best.agent {
        message["storage"]["aim-agent"] = agent.into();
    }
}

/// Arms Watch for the drill the player starts next (the lobby's Watch button, then Start).
#[tauri::command]
pub fn native_watch(state: State<'_, SharedState>) {
    state.native.engine.round.arm_watch();
}

/// The engine starts once the startup skin updates are done, with the checked custom skin list.
async fn start_engine(state: &SharedState, window: &WebviewWindow) -> Result<(), String> {
    state.skins.wait_ready().await;
    state.native.engine.ensure(window, state.skins.env()).await
}

/// `start`, `resume`, `replay`, `restart`, `quit-round`, `handback`.
#[tauri::command]
pub fn native_cmd(state: State<'_, SharedState>, kind: String, storage: Option<Value>) {
    let engine = &state.native.engine;
    if let Some(message) = round::command_message(&kind, storage.as_ref(), engine.round.locked().as_deref()) {
        engine.send(&message);
    }
}

/// Swaps the held weapon's skin in the paused round; true once the engine has it.
#[tauri::command]
pub async fn native_prepare_skin(state: State<'_, SharedState>, weapon: String, storage: Value) -> CmdResult<bool> {
    let engine = &state.native.engine;
    let Some(clean) = round::clean_skin(&weapon, &storage) else { return Ok(false) };
    let Some((request, answer)) = engine.round.begin_skin() else { return Ok(false) };
    if !engine.send(&json!({ "type": "prepare-skin", "request": request, "weapon": weapon, "storage": clean })) {
        return Ok(false);
    }
    Ok(tokio::time::timeout(SKIN_WAIT, answer).await.is_ok_and(|a| a.unwrap_or(false)))
}

/// Starts the download in the background; the page follows it through `native_state`.
#[tauri::command]
pub fn native_install(state: State<'_, SharedState>) {
    let state = state.inner().clone();
    tauri::async_runtime::spawn(async move {
        let _ = state.native.install.install().await;
    });
}

#[tauri::command]
pub fn native_install_cancel(state: State<'_, SharedState>) {
    state.native.install.cancel();
}

#[tauri::command]
pub async fn native_uninstall(state: State<'_, SharedState>) -> CmdResult<()> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        state.native.engine.shutdown_blocking();
        state.native.install.uninstall()
    })
    .await
    .map_err(crate::error::cmd_err)?
}
