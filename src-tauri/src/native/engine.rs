//! The native engine process (aimval-engine.exe in round-only mode) and its pipe (port of upstream
//! `app/native-round.js` start/stop). AimPro is the pipe server; the engine connects, then each side
//! sends one JSON message per line. The engine window is owned by the game window (one taskbar button).

use super::events::{emit, Round};
use crate::util::json::str_field;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tauri::WebviewWindow;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use tokio::process::{Child, Command};
use tokio::sync::{mpsc, oneshot, watch};

/// Start-up to "hello" takes 14-26 s; room for slow PCs.
const HELLO_WAIT: Duration = Duration::from_secs(90);
const APP_ID: &str = "local.aimtrainer.offline";

#[derive(Clone)]
enum Hello {
    Waiting,
    Ok,
    Failed(String),
}

/// One running engine.
struct Link {
    id: u64,
    out: mpsc::UnboundedSender<String>,
    hello: watch::Receiver<Hello>,
    kill: Option<oneshot::Sender<()>>,
}

pub struct Engine {
    native: PathBuf,
    /// Holds `site/` and `base/`, the web files the engine also reads (resources/web: no second copy).
    web: PathBuf,
    log_dir: PathBuf,
    run_dir: PathBuf,
    link: Mutex<Option<Link>>,
    next_id: AtomicU64,
    pub round: Round,
}

impl Engine {
    pub fn new(native: PathBuf, web: PathBuf, user_data: &std::path::Path) -> Self {
        let run_dir = user_data.join("runs");
        Self {
            native,
            web,
            log_dir: user_data.join("engine-logs"),
            round: Round::new(run_dir.clone()),
            run_dir,
            link: Mutex::new(None),
            next_id: AtomicU64::new(1),
        }
    }

    pub fn running(&self) -> bool {
        self.link.lock().is_ok_and(|l| l.is_some())
    }

    /// Sends a message to the running engine; false when there is none.
    pub fn send(&self, message: &Value) -> bool {
        self.round.before_send(str_field(message, "type"));
        let Ok(link) = self.link.lock() else { return false };
        link.as_ref().is_some_and(|l| l.out.send(format!("{message}\n")).is_ok())
    }

    /// Starts the engine if needed and waits until it said hello. `skins`: the custom skin variables it starts with.
    pub async fn ensure(self: &Arc<Self>, window: &WebviewWindow, skins: Vec<(String, String)>) -> Result<(), String> {
        let existing = self.link.lock().map_err(|_| "engine state poisoned")?.as_ref().map(|l| l.hello.clone());
        let mut hello = match existing {
            Some(hello) => hello,
            None => self.start(window, skins)?,
        };
        let state = hello.wait_for(|h| !matches!(h, Hello::Waiting)).await.map_err(|_| "the engine stopped")?.clone();
        match state {
            Hello::Failed(reason) => Err(reason),
            _ => Ok(()),
        }
    }

    /// Asks the engine to close, and kills it if it has not after 1.5 s. Blocks (uninstall, a new map, app exit).
    pub fn shutdown_blocking(&self) {
        if !self.send(&json!({ "type": "shutdown" })) {
            return;
        }
        // 1.5 s to close by itself, then killed; either way, wait (up to 3.5 s) until its task has let go.
        for tick in 0..35 {
            std::thread::sleep(Duration::from_millis(100));
            if !self.running() {
                return;
            }
            if tick == 15 {
                if let Some(kill) = self.link.lock().ok().and_then(|mut l| l.as_mut().and_then(|l| l.kill.take())) {
                    let _ = kill.send(());
                }
            }
        }
    }

    fn start(self: &Arc<Self>, window: &WebviewWindow, skins: Vec<(String, String)>) -> Result<watch::Receiver<Hello>, String> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let pipe = format!("aimpro-round-{}-{id}", std::process::id());
        let server = ServerOptions::new()
            .first_pipe_instance(true)
            .create(format!(r"\\.\pipe\{pipe}"))
            .map_err(|e| format!("could not open the engine pipe: {e}"))?;
        let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as usize;
        let slash = |p: &std::path::Path| p.to_string_lossy().replace('\\', "/");
        let assets = self.native.join("assets-local");
        let child = Command::new(self.native.join("aimval-engine.exe"))
            .args(["--host-pipe", &pipe, "--owner-hwnd", &hwnd.to_string(), "--app-id", APP_ID])
            .env("AIMVAL_PACK_ROOT", assets.join("content"))
            .env("AIMVAL_UPSTREAM", slash(&self.web))
            .env("AIMVAL_ASSETS", &assets)
            .env("AIMVAL_RECORD_DIR", &self.run_dir)
            .env("AIMVAL_LOG_DIR", &self.log_dir)
            .envs(skins)
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("could not start the native engine: {e}"))?;
        log::info!("native engine: started (pipe {pipe})");
        let (out, out_rx) = mpsc::unbounded_channel();
        let (hello_tx, hello) = watch::channel(Hello::Waiting);
        let (kill, kill_rx) = oneshot::channel();
        *self.link.lock().map_err(|_| "engine state poisoned")? = Some(Link { id, out, hello: hello.clone(), kill: Some(kill) });
        let (engine, window) = (self.clone(), window.clone());
        tauri::async_runtime::spawn(async move { engine.run(id, server, child, out_rx, hello_tx, kill_rx, window).await });
        Ok(hello)
    }

    #[allow(clippy::too_many_arguments)] // one task's parts, handed over once
    async fn run(
        self: Arc<Self>, id: u64, server: NamedPipeServer, mut child: Child, out_rx: mpsc::UnboundedReceiver<String>,
        hello_tx: watch::Sender<Hello>, kill_rx: oneshot::Receiver<()>, window: WebviewWindow,
    ) {
        let spawned = SystemTime::now();
        let mut hello_rx = hello_tx.subscribe();
        let late = async {
            let waited = tokio::time::timeout(HELLO_WAIT, hello_rx.wait_for(|h| !matches!(h, Hello::Waiting))).await;
            if waited.is_ok_and(|r| r.is_ok()) {
                std::future::pending::<()>().await;
            }
            "the engine did not start within 90 s".to_string()
        };
        let reason = tokio::select! {
            reason = self.serve(server, out_rx, &hello_tx, &window) => reason,
            status = child.wait() => self.exit_reason(status.ok().and_then(|s| s.code()), spawned),
            reason = late => reason,
            _ = kill_rx => "stopped".to_string(),
        };
        let _ = child.start_kill();
        hello_tx.send_replace(Hello::Failed(reason.clone()));
        log::info!("native engine: {reason}");
        let mine = self.link.lock().ok().is_some_and(|mut l| {
            let mine = l.as_ref().is_some_and(|l| l.id == id);
            if mine {
                *l = None;
            }
            mine
        });
        if mine {
            self.round.reset();
            emit(&window, &json!({ "type": "closed", "msg": reason }));
        }
    }

    /// Reads the engine's messages and writes ours until the pipe closes.
    async fn serve(
        &self, server: NamedPipeServer, mut out_rx: mpsc::UnboundedReceiver<String>, hello_tx: &watch::Sender<Hello>,
        window: &WebviewWindow,
    ) -> String {
        if let Err(e) = server.connect().await {
            return format!("pipe error: {e}");
        }
        let (reader, mut writer) = tokio::io::split(server);
        let mut lines = BufReader::new(reader).lines();
        loop {
            tokio::select! {
                line = lines.next_line() => match line {
                    Ok(Some(line)) => match serde_json::from_str::<Value>(&line) {
                        Ok(message) => {
                            if message.get("type").and_then(Value::as_str) == Some("hello") {
                                hello_tx.send_replace(Hello::Ok);
                            }
                            self.round.on_message(message, window);
                        }
                        Err(e) => log::warn!("native engine: bad line: {e}"),
                    },
                    Ok(None) => return "pipe closed".into(),
                    Err(e) => return format!("pipe error: {e}"),
                },
                out = out_rx.recv() => match out {
                    Some(text) => if let Err(e) = writer.write_all(text.as_bytes()).await { return format!("pipe error: {e}") },
                    None => return "stopped".into(),
                },
            }
        }
    }

    /// On a start-up error the engine writes the reason to client-error.txt and exits 1.
    fn exit_reason(&self, code: Option<i32>, spawned: SystemTime) -> String {
        let code_text = code.map_or("?".into(), |c| c.to_string());
        let file = self.log_dir.join("client-error.txt");
        let fresh = std::fs::metadata(&file)
            .and_then(|m| m.modified())
            .is_ok_and(|t| t + Duration::from_secs(2) >= spawned);
        let why = (code != Some(0) && fresh)
            .then(|| std::fs::read_to_string(&file).ok())
            .flatten()
            .and_then(|text| text.lines().next().map(|l| l.chars().take(300).collect::<String>()))
            .filter(|l| !l.trim().is_empty());
        match why {
            Some(why) => format!("engine exit {code_text}: {why}"),
            None => format!("engine exit {code_text}"),
        }
    }
}
