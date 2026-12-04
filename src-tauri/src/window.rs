//! The game window: a WebView2 window on the local server, started with the same Chromium
//! switches the Electron build used for frame pacing, plus the desktop bridge script.

use crate::display;
use crate::state::AppState;
use serde_json::json;
use tauri::utils::config::BackgroundThrottlingPolicy;
use tauri::webview::Color;
use tauri::{AppHandle, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_opener::OpenerExt;

const BRIDGE: &str = include_str!("../../shell/desktop-bridge.js");
const START_PATH: &str = "/aim";

/// Chromium switches. Tauri's own defaults (first entry) must be kept when these are replaced.
/// - no VSync unless the player turned it on: renders at the display's full refresh rate
/// - discrete GPU, no background throttling: steady frame times
/// - larger GPU shader caches: no recompiling (and stutter) on a map's first round
/// - SharedArrayBuffer: the threaded engine hands mouse input to its worker through shared memory
/// - autoplay without a click, as in Electron: game audio starts with the round
fn browser_args(vsync: bool) -> String {
    let mut args = vec![
        "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection",
        "--enable-features=SharedArrayBuffer",
        "--force_high_performance_gpu",
        "--disable-renderer-backgrounding",
        "--disable-background-timer-throttling",
        "--disable-backgrounding-occluded-windows",
        "--gpu-disk-cache-size-kb=262144",
        "--gpu-program-cache-size-kb=131072",
        "--force-prefers-no-reduced-motion",
        "--autoplay-policy=no-user-gesture-required",
    ];
    if !vsync {
        args.push("--disable-gpu-vsync");
    }
    args.join(" ")
}

/// The bridge script with this session's shell info filled in.
fn bridge_script(app: &AppHandle, state: &AppState) -> String {
    let info = json!({
        "origin": state.origin(),
        "version": app.package_info().version.to_string(),
        "vsync": state.vsync_at_start,
        "vsyncSaved": state.vsync_saved(),
        "displays": display::displays(),
    });
    BRIDGE.replace("\"__AIM_SHELL_INFO__\"", &info.to_string())
}

fn is_local(url: &Url, port: u16) -> bool {
    matches!(url.host_str(), Some("localhost" | "127.0.0.1")) && url.port() == Some(port)
}

pub fn open(app: &AppHandle, state: &AppState) -> Result<WebviewWindow, Box<dyn std::error::Error>> {
    let start = Url::parse(&format!("{}{START_PATH}", state.origin()))?;
    let port = state.port;
    let opener = app.clone();
    let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(start))
        .title("openVaim")
        .inner_size(1600.0, 900.0)
        .min_inner_size(960.0, 540.0)
        .maximized(true)
        .background_color(Color(15, 25, 35, 255))
        .data_directory(state.paths.user_data.clone())
        .additional_browser_args(&browser_args(state.vsync_at_start))
        .background_throttling(BackgroundThrottlingPolicy::Disabled)
        .initialization_script(bridge_script(app, state))
        .on_navigation(move |url| {
            if is_local(url, port) || matches!(url.scheme(), "about" | "data" | "blob") {
                return true;
            }
            // Outside pages open in the player's browser, never in the game window.
            if matches!(url.scheme(), "http" | "https") {
                let _ = opener.opener().open_url(url.as_str(), None::<&str>);
            }
            false
        })
        .build()?;
    Ok(window)
}
