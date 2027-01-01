//! A folder of named JSON records the Creator saves for reuse: copycat runs and bot presets.
//! One generic type covers both; each kind supplies its folder, default name and validator.

use crate::util::fsx::{hex_only, json_files, remove_any};
use crate::util::json::{clip, read_value, write_atomic};
use crate::util::time::{now_stamp, random_hex16};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

const MAX_NAME: usize = 40;
const MAX_RECORD_BYTES: usize = 4 * 1024 * 1024;

pub struct Library {
    dir: PathBuf,
    default_name: &'static str,
    is_valid: fn(&Value) -> bool,
}

impl Library {
    /// Copycat runs: a recorded movement track (`hz`, `secs`, flat `p` of 6-number frames).
    pub fn runs(user_data: &Path) -> Self {
        Self { dir: user_data.join("studio-runs"), default_name: "My run", is_valid: valid_run }
    }

    /// Bot presets: a movement type and its settings object.
    pub fn bots(user_data: &Path) -> Self {
        Self { dir: user_data.join("studio-bots"), default_name: "My bot", is_valid: valid_bot }
    }

    fn file(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{}.json", hex_only(id)))
    }

    fn name(&self, name: Option<&Value>) -> String {
        let text = clip(name.and_then(Value::as_str).unwrap_or("").trim(), MAX_NAME);
        if text.is_empty() { self.default_name.to_string() } else { text }
    }

    /// Every valid record, newest first.
    pub fn list(&self) -> Vec<Value> {
        let mut records: Vec<Value> = json_files(&self.dir)
            .iter()
            .filter_map(|file| read_value(file))
            .filter(|record| (self.is_valid)(record))
            .collect();
        records.sort_by(|a, b| created(b).cmp(created(a)));
        records
    }

    /// Saves a new record built from `fields` plus a fresh id, name and creation time.
    pub fn save(&self, name: Option<&Value>, fields: Map<String, Value>) -> Result<Value, String> {
        let mut record = Map::new();
        record.insert("id".into(), json!(random_hex16()));
        record.insert("name".into(), json!(self.name(name)));
        record.extend(fields);
        record.insert("created".into(), json!(now_stamp()));
        let record = Value::Object(record);
        if !(self.is_valid)(&record) {
            return Err(format!("That isn't a valid {}.", self.default_name.trim_start_matches("My ")));
        }
        if record.to_string().len() > MAX_RECORD_BYTES {
            return Err("That is too big to save.".into());
        }
        write_atomic(&self.file(record["id"].as_str().unwrap_or_default()), &record).map_err(|e| e.to_string())?;
        Ok(record)
    }

    pub fn rename(&self, id: &str, name: Option<&Value>) -> Result<Value, String> {
        let file = self.file(id);
        let mut record = read_value(&file).ok_or("That item no longer exists.")?;
        record["name"] = json!(self.name(name));
        write_atomic(&file, &record).map_err(|e| e.to_string())?;
        Ok(record)
    }

    pub fn remove(&self, id: &str) -> Result<(), String> {
        remove_any(&self.file(id)).map_err(|e| e.to_string())
    }
}

fn created(record: &Value) -> &str {
    record.get("created").and_then(Value::as_str).unwrap_or("")
}

fn finite(value: Option<&Value>) -> Option<f64> {
    value.and_then(Value::as_f64).filter(|n| n.is_finite())
}

fn valid_run(record: &Value) -> bool {
    let has_id = record.get("id").and_then(Value::as_str).is_some_and(|id| !id.is_empty());
    has_id && valid_track(record.get("track"))
}

/// A recorded movement track, as the Creator produces it.
pub fn valid_track(track: Option<&Value>) -> bool {
    let Some(track) = track else { return false };
    let points = track.get("p").and_then(Value::as_array);
    finite(track.get("hz")).is_some_and(|hz| hz > 0.0)
        && finite(track.get("secs")).is_some()
        && points.is_some_and(|p| p.len() >= 6 && p.len() % 6 == 0 && p.iter().all(|n| finite(Some(n)).is_some()))
}

/// Movement data recorded with newer runs, kept only when valid (the run still plays without it): `m` has 4
/// numbers per frame of `p` (movement state, its age, look, move direction) and `agent` is who recorded it.
pub fn moves_of(track: &Value) -> Map<String, Value> {
    let frames = track.get("p").and_then(Value::as_array).map_or(0, Vec::len) / 6;
    let mut out = Map::new();
    if let Some(m) = track.get("m").filter(|m| m.as_array().is_some_and(|m| m.len() == frames * 4 && m.iter().all(|n| finite(Some(n)).is_some()))) {
        out.insert("m".into(), m.clone());
    }
    let agent = track.get("agent").and_then(Value::as_str);
    if let Some(agent) = agent.filter(|a| (1..=16).contains(&a.len()) && a.bytes().all(|b| b.is_ascii_lowercase())) {
        out.insert("agent".into(), json!(agent));
    }
    out
}

const BOT_MOVES: [&str; 6] = ["still", "strafe", "peek", "cross", "patrol", "copycat"];

fn valid_bot(record: &Value) -> bool {
    let has_id = record.get("id").and_then(Value::as_str).is_some_and(|id| !id.is_empty());
    let move_ok = record.get("move").and_then(Value::as_str).is_some_and(|m| BOT_MOVES.contains(&m));
    has_id && move_ok && record.get("settings").is_some_and(Value::is_object)
}
