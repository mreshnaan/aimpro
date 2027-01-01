//! What a round is doing, and the engine's messages on their way to the page (port of upstream
//! `app/native-round.js` onMessage/send bookkeeping). The page gets every message through
//! `window.__aimNativeEmit` (shell/desktop-bridge.js), as `__aimDesktop.native.onEvent` listeners.

use crate::util::json::str_field;
use base64::Engine as _;
use serde_json::Value;
use super::runs::Runs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::async_runtime::JoinHandle;
use tauri::WebviewWindow;
use tokio::sync::oneshot;

const ROUND_STARTERS: [&str; 5] = ["start", "resume", "replay", "restart", "load"];
/// How long an armed Watch waits for its round to load.
const WATCH_WINDOW: Duration = Duration::from_secs(120);

pub struct Round {
    pub in_round: AtomicBool,
    /// The drill's locked agent, applied to every settings snapshot of the round.
    pub locked: Mutex<Option<String>>,
    skin_paused: AtomicBool,
    skin_request: AtomicU64,
    pending_skin: Mutex<Option<(u64, oneshot::Sender<bool>)>>,
    handback: Mutex<Option<JoinHandle<()>>>,
    watch_armed: Mutex<Option<Instant>>,
    pub runs: Runs,
}

/// Sends a message to the page's `__aimDesktop.native.onEvent` listeners.
pub fn emit(window: &WebviewWindow, message: &Value) {
    let _ = window.eval(format!("window.__aimNativeEmit&&window.__aimNativeEmit({message})"));
}

impl Round {
    pub fn new(run_dir: PathBuf) -> Self {
        Self {
            in_round: AtomicBool::new(false),
            locked: Mutex::new(None),
            skin_paused: AtomicBool::new(false),
            skin_request: AtomicU64::new(0),
            pending_skin: Mutex::new(None),
            handback: Mutex::new(None),
            watch_armed: Mutex::new(None),
            runs: Runs::new(run_dir),
        }
    }

    pub fn locked(&self) -> Option<String> {
        self.locked.lock().ok().and_then(|l| l.clone())
    }

    /// Bookkeeping for a message about to go to the engine.
    pub fn before_send(&self, kind: &str) {
        let starts = ROUND_STARTERS.contains(&kind);
        if starts || kind == "quit-round" || kind == "shutdown" {
            self.skin_paused.store(false, Ordering::Relaxed);
            self.settle_skin(None, false);
        }
        if starts {
            self.in_round.store(true, Ordering::Relaxed);
            // A late focus re-check must not pull focus off a round that has started again.
            if let Some(timer) = self.handback.lock().ok().and_then(|mut h| h.take()) {
                timer.abort();
            }
        }
        if kind == "quit-round" {
            self.in_round.store(false, Ordering::Relaxed);
        }
    }

    /// The engine stopped: nothing is running any more.
    pub fn reset(&self) {
        self.in_round.store(false, Ordering::Relaxed);
        self.skin_paused.store(false, Ordering::Relaxed);
        self.settle_skin(None, false);
    }

    /// A new skin request while the round is paused, or `None` when a skin cannot change now.
    pub fn begin_skin(&self) -> Option<(u64, oneshot::Receiver<bool>)> {
        if !self.skin_paused.load(Ordering::Relaxed) {
            return None;
        }
        self.settle_skin(None, false);
        let request = self.skin_request.fetch_add(1, Ordering::Relaxed) + 1;
        let (tx, rx) = oneshot::channel();
        *self.pending_skin.lock().ok()? = Some((request, tx));
        Some((request, rx))
    }

    /// Answers the pending skin request (only `request` when given, so an old answer cannot finish a newer one).
    fn settle_skin(&self, request: Option<u64>, ok: bool) {
        let Ok(mut pending) = self.pending_skin.lock() else { return };
        if pending.as_ref().is_some_and(|(id, _)| request.map_or(true, |r| r == *id)) {
            if let Some((_, tx)) = pending.take() {
                let _ = tx.send(ok);
            }
        }
    }

    /// A message from the engine: update the round, bring the game window back when the round hands over,
    /// and pass it on to the page.
    pub fn on_message(&self, mut m: Value, window: &WebviewWindow) {
        let kind = str_field(&m, "type").to_string();
        let request = m.get("request").and_then(Value::as_u64);
        match kind.as_str() {
            // Recording rows come every frame: straight to the page.
            "studio-take" => return emit(window, &m),
            "skin-ready" => return self.settle_skin(request.or(Some(0)), m.get("ok") == Some(&Value::Bool(true))),
            // A refused skin request does not end the paused round.
            "error" if m.get("for").and_then(Value::as_str) == Some("prepare-skin") => return self.settle_skin(request, false),
            "paused" => self.skin_paused.store(true, Ordering::Relaxed),
            "ready" | "restarted" | "result" | "error" => {
                self.skin_paused.store(false, Ordering::Relaxed);
                self.settle_skin(None, false);
            }
            _ => {}
        }
        log::info!("native engine: {kind} {}", m.get("reason").or_else(|| m.get("msg")).map_or(String::new(), Value::to_string));
        let load_failed = kind == "error" && m.get("for").and_then(Value::as_str) == Some("load");
        if kind == "result" || load_failed {
            self.in_round.store(false, Ordering::Relaxed);
        }
        if kind == "result" {
            self.runs.finished(m.get("runFile").and_then(Value::as_str), m.get("score").and_then(Value::as_f64));
        }
        if matches!(kind.as_str(), "paused" | "ready") {
            inline_frame(&mut m);
        }
        let reason = str_field(&m, "reason");
        // "nofocus": Windows never gave the round window the foreground, so the menu comes forward with its
        // pause screen; a plain "focus" pause (the player Alt+Tabbed away) does not.
        if (kind == "paused" && matches!(reason, "escape" | "agent" | "nofocus")) || kind == "result" || kind == "error" {
            self.hand_back(window, if kind == "result" { 1700 } else { 400 });
        }
        emit(window, &m);
    }

    /// Focus back to the game window, checked again once the engine window has hidden.
    fn hand_back(&self, window: &WebviewWindow, recheck_ms: u64) {
        let _ = window.show();
        let _ = window.set_focus();
        let window = window.clone();
        let timer = tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(recheck_ms)).await;
            if !window.is_focused().unwrap_or(true) {
                let _ = window.set_focus();
            }
        });
        if let Some(old) = self.handback.lock().ok().and_then(|mut h| h.replace(timer)) {
            old.abort();
        }
    }

    /// Arms Watch: the next load plays the drill's best run instead of a new round (for 2 minutes).
    pub fn arm_watch(&self) {
        if let Ok(mut armed) = self.watch_armed.lock() {
            *armed = Some(Instant::now());
        }
    }

    /// True once if Watch was armed for this load.
    pub fn take_watch(&self) -> bool {
        self.watch_armed.lock().ok().and_then(|mut armed| armed.take()).is_some_and(|at| at.elapsed() < WATCH_WINDOW)
    }
}

/// `paused` / `ready` carry a frozen frame as a jpg file path: the page gets it as a data URL.
fn inline_frame(m: &mut Value) {
    let Some(path) = m.get("frame").and_then(Value::as_str).filter(|p| !p.is_empty()).map(PathBuf::from) else { return };
    match frame_url(&path) {
        Some(url) => m["frame"] = url.into(),
        None => { m.as_object_mut().map(|o| o.remove("frame")); }
    }
}

fn frame_url(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let _ = std::fs::remove_file(path);
    Some(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}
