//! Messages from Rust to the game page: `window.__aimEmit(channel, message)` (shell/desktop-bridge.js) hands
//! them to the listeners of that channel (`__aimDesktop.native.onEvent`, `__aimDesktop.skins.onProgress`).

use serde_json::Value;
use tauri::WebviewWindow;

pub fn emit(window: &WebviewWindow, channel: &str, message: &Value) {
    let channel = Value::from(channel);
    let _ = window.eval(format!("window.__aimEmit&&window.__aimEmit({channel},{message})"));
}
