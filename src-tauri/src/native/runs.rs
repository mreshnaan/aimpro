//! The engine's round recordings (`runs/run-<code>-<time>.json`, the inputs of every finished native
//! round) and Watch. Upstream watches other players' top-10 runs from its online leaderboards; AimPro is
//! offline, so Watch plays back the player's own best run of a drill (`runs/best-<code>.json`).

use crate::util::fsx::write_bytes_atomic;
use crate::util::json::read_value;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Recent round files kept (best runs are kept apart, one per drill).
const KEEP_RUNS: usize = 30;

pub struct Runs {
    dir: PathBuf,
}

/// A run to watch: its file and the agent it was played with.
pub struct Watch {
    pub file: PathBuf,
    pub agent: Option<String>,
}

impl Runs {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// After a round: keep it as the drill's best if it beats the old best, then drop old round files.
    pub fn finished(&self, run_file: Option<&str>, score: Option<f64>) {
        if let (Some(file), Some(score)) = (run_file.map(Path::new), score) {
            if let Some(code) = code_of(file) {
                let best = self.best_file(&code);
                if best_score(&best).map_or(true, |old| score > old) {
                    if let Err(error) = std::fs::read(file).and_then(|bytes| write_bytes_atomic(&best, &bytes)) {
                        log::warn!("native engine: could not keep the best run of {code}: {error}");
                    }
                }
            }
        }
        self.prune();
    }

    /// The best run of a drill, if one was recorded.
    pub fn best(&self, code: &str) -> Option<Watch> {
        if !is_code(code) {
            return None;
        }
        let file = self.best_file(code);
        let run = read_value(&file)?;
        let agent = run.get("agent").and_then(Value::as_str).filter(|a| is_agent(a)).map(str::to_string);
        Some(Watch { file, agent })
    }

    /// How many drills have a best run to watch.
    pub fn best_count(&self) -> usize {
        std::fs::read_dir(&self.dir).map_or(0, |entries| {
            entries.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("best-")).count()
        })
    }

    fn best_file(&self, code: &str) -> PathBuf {
        self.dir.join(format!("best-{code}.json"))
    }

    fn prune(&self) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else { return };
        let mut runs: Vec<(SystemTime, PathBuf)> = entries
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("run-"))
            .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
            .collect();
        runs.sort_by_key(|run| std::cmp::Reverse(run.0));
        for (_, old) in runs.into_iter().skip(KEEP_RUNS) {
            let _ = std::fs::remove_file(old);
        }
    }
}

/// `run-<16 hex>-<digits>.json` → the drill code.
fn code_of(file: &Path) -> Option<String> {
    let name = file.file_name()?.to_str()?;
    let rest = name.strip_prefix("run-")?.strip_suffix(".json")?;
    let (code, stamp) = rest.split_once('-')?;
    (is_code(code) && !stamp.is_empty() && stamp.bytes().all(|b| b.is_ascii_digit())).then(|| code.to_ascii_lowercase())
}

fn best_score(file: &Path) -> Option<f64> {
    read_value(file)?.pointer("/result/score")?.as_f64()
}

fn is_code(code: &str) -> bool {
    code.len() == 16 && code.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_agent(agent: &str) -> bool {
    (2..=16).contains(&agent.len()) && agent.bytes().all(|b| b.is_ascii_lowercase())
}

#[cfg(test)]
#[path = "tests/runs.rs"]
mod tests;
