//! The drill catalog the lobby reads: bundled drills (training-set.json), the player's own names
//! for them, and the picks made on each card (enemy rank, Match lobby tweaks, Aim Rush bots).
//! Persisted choices live in the data folder.

use crate::paths::Paths;
use crate::util::json::{read_value, str_field, write_atomic};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::Mutex;

/// A small `{ key: value }` map saved as one JSON file.
pub struct MapFile {
    path: PathBuf,
    values: Mutex<Map<String, Value>>,
}

impl MapFile {
    pub fn load(path: PathBuf) -> Self {
        let values = read_value(&path).and_then(|v| v.as_object().cloned()).unwrap_or_default();
        Self { path, values: Mutex::new(values) }
    }

    pub fn get_value(&self, key: &str) -> Option<Value> {
        self.values.lock().ok()?.get(key).cloned()
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.get_value(key)?.as_str().map(str::to_string)
    }

    /// Sets (`Some`) or clears (`None`) a key and saves the file.
    pub fn set_value(&self, key: &str, value: Option<Value>) -> std::io::Result<()> {
        let mut values = self.values.lock().map_err(|_| std::io::Error::other("store poisoned"))?;
        match value {
            Some(v) => values.insert(key.to_string(), v),
            None => values.remove(key),
        };
        write_atomic(&self.path, &*values)
    }

    pub fn set(&self, key: &str, value: Option<&str>) -> std::io::Result<()> {
        self.set_value(key, value.map(Value::from))
    }
}

pub struct Catalog {
    /// Bundled drill cards, in lobby order.
    pub items: Vec<Value>,
    /// Bundled scenes by share code.
    pub scenes: Map<String, Value>,
    pub drill_names: MapFile,
    pub enemy_ranks: MapFile,
    /// Round length, headshots only and tracking picks per drill (Match lobby).
    pub drill_tweaks: MapFile,
    /// Bot count and Mirror per Aim Rush card.
    pub aim_rush_room: MapFile,
    lobby_hidden: PathBuf,
}

/// The code a Creator drill gets when it is exported to the lobby (`tools/export-studio-drills.mjs`).
pub fn lobby_code_of(code: &str) -> String {
    hex::encode(Sha256::digest(format!("creator-to-lobby:{code}")))[..16].to_string()
}

impl Catalog {
    pub fn load(paths: &Paths) -> Self {
        let set = read_value(&paths.training_set).unwrap_or_default();
        Self {
            items: set.get("items").and_then(Value::as_array).cloned().unwrap_or_default(),
            scenes: set.get("scenes").and_then(Value::as_object).cloned().unwrap_or_default(),
            drill_names: MapFile::load(paths.data_file("drill-names.json")),
            enemy_ranks: MapFile::load(paths.data_file("enemy-ranks.json")),
            drill_tweaks: MapFile::load(paths.data_file("drill-tweaks.json")),
            aim_rush_room: MapFile::load(paths.data_file("aim-rush-room.json")),
            lobby_hidden: paths.data_file("lobby-hidden.json"),
        }
    }

    pub fn item(&self, code: &str) -> Option<&Value> {
        self.items.iter().find(|i| str_field(i, "shareCode") == code)
    }

    /// The name shown on a bundled drill's card: the player's own, else the drill's.
    pub fn display_name(&self, item: &Value) -> String {
        let code = str_field(item, "shareCode");
        self.drill_names.get(code).unwrap_or_else(|| str_field(item, "name").to_string())
    }

    /// A bundled item with the player's name applied.
    pub fn named_item(&self, item: &Value) -> Value {
        let mut out = item.clone();
        if let Some(name) = self.drill_names.get(str_field(item, "shareCode")) {
            out["name"] = Value::from(name);
        }
        out
    }

    /// A bundled scene with the player's name applied.
    pub fn bundled_scene(&self, code: &str) -> Option<Value> {
        let mut scene = self.scenes.get(code)?.clone();
        if let Some(name) = self.drill_names.get(code) {
            scene["name"] = Value::from(name);
        }
        Some(scene)
    }

    /// A Creator drill that already has a shuffled lobby version stays off the main page.
    pub fn is_exported(&self, code: &str) -> bool {
        self.scenes.contains_key(&lobby_code_of(code))
    }

    /// Creator drills the player hid from the main page (`lobby-hidden.json`).
    pub fn hidden_codes(&self) -> Vec<String> {
        read_value(&self.lobby_hidden)
            .and_then(|v| v.as_array().cloned())
            .map(|list| list.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .unwrap_or_default()
    }
}
