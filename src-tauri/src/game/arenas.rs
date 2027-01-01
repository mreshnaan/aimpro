//! Arenas built in the Studio (Aim Rush, Fast Aim) have a shaded picture instead of a clean minimap, so the drill
//! plan draws them from the boxes the bots steer by, read once from the Studio's `map-solids.js`.

use super::drill_plan::{r2, Point};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

const ARENAS: [&str; 3] = ["aimrush1", "aimrush2", "fastreflex"];

pub struct Arena {
    pub floor: Vec<Point>,
    pub boxes: Vec<[f64; 5]>,
    pub holes: Vec<[f64; 4]>,
}

/// Reads `"<id>":{solids:[...],bounds:[...]}` from the Studio's map-solids.js.
fn read_arena(text: &str, id: &str) -> Option<Arena> {
    let start = [format!("\"{id}\":"), format!("{id}:")].iter().find_map(|key| text.find(key.as_str()).map(|i| i + key.len()))?;
    let body = text[start..].trim_start();
    let object = &body[..=body.find('}')?];
    let object = object.replace("solids:", "\"solids\":").replace("bounds:", "\"bounds\":");
    let data: Value = serde_json::from_str(&object).ok()?;
    let list = |key: &str| -> Vec<f64> { data[key].as_array().into_iter().flatten().filter_map(Value::as_f64).collect() };
    let (solids, bounds) = (list("solids"), list("bounds"));
    let [x0, x1, z0, z1] = <[f64; 4]>::try_from(bounds.get(..4)?).ok()?;
    let boxes = solids.chunks_exact(6).map(|s| [r2(s[0]), r2(s[1]), r2(s[2] * 2.0), r2(s[3] * 2.0), r2(-s[5].atan2(s[4]))]).collect();
    let holes = if id == "fastreflex" { vec![[-3.25, -3.25, 3.25, 3.25], [-1.63, -1.63, 1.63, 1.63]] } else { Vec::new() };
    Some(Arena { floor: vec![[x0, z0], [x1, z0], [x1, z1], [x0, z1]], boxes, holes })
}

pub fn arenas(studio: &Path) -> &'static HashMap<&'static str, Arena> {
    static ARENA_CACHE: OnceLock<HashMap<&'static str, Arena>> = OnceLock::new();
    ARENA_CACHE.get_or_init(|| {
        let text = std::fs::read_to_string(studio.join("map-solids.js")).unwrap_or_else(|error| {
            log::warn!("drill plan arenas: {error}");
            String::new()
        });
        ARENAS.iter().filter_map(|&id| Some((id, read_arena(&text, id)?))).collect()
    })
}
