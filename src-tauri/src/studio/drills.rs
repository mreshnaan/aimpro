//! The player's Creator drills and the copycat recording scene (port of upstream
//! `app/studio-store.js`). Each drill is one JSON file `{ drill, item, scene }`: `drill` is the
//! Creator's own data, `item` the lobby card, `scene` what the game loads.

use crate::util::fsx::{hex_only, json_files, remove_any};
use crate::util::json::{clip, js_length, js_string_or, read_value, truthy, write_atomic};
use crate::util::time::{now_stamp, random_hex16};
use serde_json::{json, Map, Value};
use sha1::{Digest, Sha1};
use std::path::{Path, PathBuf};

pub const RECORD_CODE: &str = "00000000000000c0";
const TYPES: [&str; 5] = ["aim", "hold", "flash", "moment", "basic"];

pub struct DrillStore {
    dir: PathBuf,
}

/// A saved drill: lobby card plus scene.
#[derive(Clone)]
pub struct Entry {
    pub item: Value,
    pub scene: Value,
    pub drill: Option<Value>,
}

impl Entry {
    pub fn code(&self) -> &str {
        self.item.get("shareCode").and_then(Value::as_str).unwrap_or("")
    }
}

fn scene_hash(text: &str) -> String {
    hex::encode(Sha1::digest(text.as_bytes()))[..16].to_string()
}

/// The lobby card and scene for a document; shared by saved drills and the recording.
fn card_and_scene(doc: &Value, code: &str, name: &str, desc: &str, kind: &str, created: &str, updated: &str) -> (Value, Value) {
    let text = doc.to_string();
    let scene_key = format!("studio-{code}");
    let map_id = doc.pointer("/environment/map").filter(|m| truthy(Some(m))).cloned().unwrap_or(Value::Null);
    let par = doc.pointer("/rules/moment/parSeconds").filter(|p| truthy(Some(p))).cloned().unwrap_or(Value::Null);
    let blocks = doc.get("blocks").and_then(Value::as_array).map_or(0, Vec::len);
    let item = json!({
        "createTime": created, "description": desc, "docBytes": js_length(&text), "featured": false,
        "mapId": map_id, "name": name, "parSeconds": par, "playCount": 0, "sceneKey": scene_key,
        "shareCode": code, "sort": 90, "status": 1, "type": kind, "updateTime": updated,
    });
    let scene = json!({
        "authorNickname": "You", "authorUid": "local", "blockCount": blocks, "createTime": created,
        "description": desc, "docBytes": js_length(&text), "name": name, "playCount": 0,
        "sceneHash": scene_hash(&text), "sceneKey": scene_key, "schemaVersion": 2, "shareCode": code,
        "updateTime": updated, "doc": text,
    });
    (item, scene)
}

fn is_scene_doc(doc: Option<&Value>) -> bool {
    doc.is_some_and(|d| d.get("schemaVersion").and_then(Value::as_i64) == Some(2) && truthy(d.get("meta")))
}

impl DrillStore {
    pub fn new(user_data: &Path) -> Self {
        Self { dir: user_data.join("studio-drills") }
    }

    fn file(&self, code: &str) -> PathBuf {
        self.dir.join(format!("{}.json", hex_only(code)))
    }

    fn record_file(&self) -> PathBuf {
        self.dir.join("recording").join("scene.json")
    }

    fn read(file: &Path) -> Option<Entry> {
        let value = read_value(file)?;
        let complete = ["drill", "item", "scene"].iter().all(|k| truthy(value.get(*k)));
        complete.then(|| Entry { item: value["item"].clone(), scene: value["scene"].clone(), drill: Some(value["drill"].clone()) })
    }

    /// Every saved drill, most recently changed first.
    pub fn all(&self) -> Vec<Entry> {
        let mut entries: Vec<Entry> = json_files(&self.dir).iter().filter_map(|f| Self::read(f)).collect();
        let updated = |e: &Entry| js_string_or(e.item.get("updateTime"), "");
        entries.sort_by_key(|e| std::cmp::Reverse(updated(e)));
        entries
    }

    /// The Creator's list view.
    pub fn list(&self) -> Value {
        Value::Array(self.all().into_iter().map(|e| json!({
            "code": e.item["shareCode"], "name": e.item["name"], "note": e.item["description"],
            "mapId": e.item["mapId"], "type": e.item["type"], "updated": e.item["updateTime"], "drill": e.drill,
        })).collect())
    }

    pub fn get(&self, code: &str) -> Option<Value> {
        Self::read(&self.file(code)).and_then(|e| e.drill)
    }

    pub fn remove(&self, code: &str) -> std::io::Result<()> {
        remove_any(&self.file(code))
    }

    /// Saves `{ drill, doc, type, keepTime }` from the Creator. Returns `{ code, drill }`.
    pub fn save(&self, payload: &Value) -> Result<Value, String> {
        let drill = payload.get("drill").filter(|d| d.is_object()).ok_or("Nothing to save.")?;
        let mut doc = payload.get("doc").cloned().filter(|d| is_scene_doc(Some(d)))
            .ok_or("The drill could not be turned into a game scene.")?;
        let old = drill.get("code").filter(|c| truthy(Some(c)))
            .and_then(|c| Self::read(&self.file(&js_string_or(Some(c), ""))));
        let code = old.as_ref().map_or_else(random_hex16, |o| o.code().to_string());
        let keep_time = truthy(payload.get("keepTime"));
        let time = match &old {
            Some(o) if keep_time => js_string_or(o.item.get("updateTime"), ""),
            _ => now_stamp(),
        };
        let created = old.as_ref().map_or(time.clone(), |o| js_string_or(o.item.get("createTime"), ""));
        doc["meta"]["id"] = json!(format!("studio-{code}"));
        let name = clip(&js_string_or(drill.get("name"), "My drill"), 60);
        let desc = clip(&js_string_or(drill.get("note"), ""), 300);
        let kind = payload.get("type").and_then(Value::as_str).filter(|t| TYPES.contains(t)).unwrap_or("basic");
        let (item, scene) = card_and_scene(&doc, &code, &name, &desc, kind, &created, &time);
        let mut saved: Map<String, Value> = drill.as_object().cloned().unwrap_or_default();
        saved.insert("code".into(), json!(code));
        write_atomic(&self.file(&code), &json!({ "drill": saved, "item": item, "scene": scene })).map_err(|e| e.to_string())?;
        Ok(json!({ "code": code, "drill": saved }))
    }

    /// Stores the scene a copycat recording plays in, listed in the lobby while recording.
    pub fn record(&self, payload: &Value) -> Result<Value, String> {
        let mut doc = payload.get("doc").cloned().filter(|d| is_scene_doc(Some(d))
            && d.pointer("/rules/studioRecord") == Some(&json!(true))).ok_or("Not a recording scene.")?;
        doc["meta"]["id"] = json!(format!("studio-{RECORD_CODE}"));
        let time = now_stamp();
        let name = clip(&js_string_or(doc.pointer("/meta/name"), "Recording"), 60);
        let (mut item, scene) = card_and_scene(&doc, RECORD_CODE, &name, "Studio recording", "basic", &time, &time);
        item["parSeconds"] = Value::Null;
        write_atomic(&self.record_file(), &json!({ "item": item, "scene": scene })).map_err(|e| e.to_string())?;
        Ok(json!({ "code": RECORD_CODE }))
    }

    pub fn recording(&self) -> Option<Entry> {
        let value = read_value(&self.record_file())?;
        (truthy(value.get("item")) && truthy(value.get("scene")))
            .then(|| Entry { item: value["item"].clone(), scene: value["scene"].clone(), drill: None })
    }

    pub fn clear_recording(&self) -> std::io::Result<()> {
        remove_any(&self.record_file())
    }
}
