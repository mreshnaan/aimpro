//! The Creator's storage commands (window.__aimDesktop.studio).

use crate::error::{cmd_err, CmdResult};
use crate::state::SharedState;
use crate::studio::library::moves_of;
use serde_json::{Map, Value};
use tauri::State;

type S<'a> = State<'a, SharedState>;

fn field(payload: &Value, key: &str) -> Option<Value> {
    payload.get(key).cloned()
}

fn id_of(payload: &Value) -> String {
    payload.get("id").and_then(Value::as_str).unwrap_or_default().to_string()
}

#[tauri::command]
pub fn studio_list(state: S) -> Value {
    state.studio.drills.list()
}

#[tauri::command]
pub fn studio_get(state: S, code: String) -> Option<Value> {
    state.studio.drills.get(&code)
}

#[tauri::command]
pub fn studio_save(state: S, payload: Value) -> CmdResult<Value> {
    state.studio.drills.save(&payload)
}

#[tauri::command]
pub fn studio_remove(state: S, code: String) -> CmdResult<()> {
    state.studio.drills.remove(&code).map_err(cmd_err)
}

#[tauri::command]
pub fn studio_record(state: S, payload: Value) -> CmdResult<Value> {
    state.studio.drills.record(&payload)
}

#[tauri::command]
pub fn studio_clear_recording(state: S) -> CmdResult<()> {
    state.studio.drills.clear_recording().map_err(cmd_err)
}

#[tauri::command]
pub fn studio_runs(state: S) -> Vec<Value> {
    state.studio.runs.list()
}

#[tauri::command]
pub fn studio_save_run(state: S, payload: Value) -> CmdResult<Value> {
    let track = field(&payload, "track").ok_or("That isn't a recorded run.")?;
    let mut kept: Map<String, Value> = ["hz", "secs", "p"].iter().filter_map(|k| Some(((*k).to_string(), track.get(*k)?.clone()))).collect();
    kept.extend(moves_of(&track));
    let track = Value::Object(kept);
    let place = payload.get("place").and_then(Value::as_str).filter(|p| !p.is_empty()).unwrap_or("range");
    let fields = Map::from_iter([("place".into(), Value::from(place)), ("track".into(), track)]);
    state.studio.runs.save(payload.get("name"), fields)
}

#[tauri::command]
pub fn studio_rename_run(state: S, payload: Value) -> CmdResult<Value> {
    state.studio.runs.rename(&id_of(&payload), payload.get("name"))
}

#[tauri::command]
pub fn studio_remove_run(state: S, id: String) -> CmdResult<()> {
    state.studio.runs.remove(&id)
}

#[tauri::command]
pub fn studio_bots(state: S) -> Vec<Value> {
    state.studio.bots.list()
}

#[tauri::command]
pub fn studio_save_bot(state: S, payload: Value) -> CmdResult<Value> {
    let fields = Map::from_iter([
        ("move".into(), field(&payload, "move").unwrap_or(Value::Null)),
        ("settings".into(), field(&payload, "settings").unwrap_or(Value::Null)),
    ]);
    state.studio.bots.save(payload.get("name"), fields)
}

#[tauri::command]
pub fn studio_rename_bot(state: S, payload: Value) -> CmdResult<Value> {
    state.studio.bots.rename(&id_of(&payload), payload.get("name"))
}

#[tauri::command]
pub fn studio_remove_bot(state: S, id: String) -> CmdResult<()> {
    state.studio.bots.remove(&id)
}
