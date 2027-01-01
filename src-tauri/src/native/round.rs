//! The messages AimPro sends the engine for a round (port of upstream `app/native-round.js` load,
//! settingsOf and prepare-skin checks). Pure functions: no process, no pipe.

use crate::util::json::{js_length, js_string_or, truthy};
use serde_json::{json, Map, Value};

/// localStorage values longer than this (history, caches) are not settings.
const BIG_VALUE: usize = 20_000;
const NATIVE_TYPES: [&str; 5] = ["aim", "hold", "flash", "moment", "basic"];
/// The engine's map ids (engine/sim/src/scene_doc.cpp kMapIds).
const MAPS: [&str; 15] = [
    "ascent", "bonsai", "triad", "plummet", "jam", "infinity", "rook", "duality", "juliett", "pitt", "port",
    "aimrush1", "aimrush2", "fastreflex", "canyon",
];
/// A drill with `rules.lockAgent` plays that agent whatever the player picked.
const LOCK_AGENTS: [&str; 9] = ["none", "jett", "neon", "chamber", "reyna", "iso", "raze", "cypher", "smonk"];
const SKIN_WEAPONS: [&str; 21] = [
    "classic", "shorty", "frenzy", "ghost", "bandit", "sheriff", "stinger", "spectre", "bucky", "judge", "bulldog",
    "guardian", "warden", "phantom", "vandal", "marshal", "outlaw", "operator", "ares", "odin", "melee",
];

/// The player's settings from a localStorage snapshot, with the drill's locked agent applied.
pub fn settings_of(storage: &Value, locked: Option<&str>) -> Value {
    let mut out = Map::new();
    for (key, value) in storage.as_object().into_iter().flatten() {
        if let Some(text) = value.as_str().filter(|t| js_length(t) <= BIG_VALUE) {
            out.insert(key.clone(), Value::from(text));
        }
    }
    if out.get("aim-native-agent").and_then(Value::as_str) == Some("smonk") {
        out.insert("aim-agent".into(), "smonk".into());
    }
    if let Some(agent) = locked {
        out.insert("aim-agent".into(), agent.into());
    }
    Value::Object(out)
}

/// The map a round plays on, if the engine knows it (also the map to download first).
pub fn map_id<'a>(doc: &'a Value, brief: &'a Value, known: Option<&'a Value>) -> Option<&'a str> {
    [doc.pointer("/environment/map"), brief.get("mapId"), known.and_then(|k| k.get("mapId"))]
        .into_iter()
        .flatten()
        .find(|v| !v.is_null())?
        .as_str()
        .filter(|m| MAPS.contains(m))
}

/// The drill's locked agent, if any.
pub fn locked_agent(doc: &Value) -> Option<String> {
    doc.pointer("/rules/lockAgent").and_then(Value::as_str).filter(|a| LOCK_AGENTS.contains(a)).map(str::to_string)
}

fn first_truthy<'a>(values: &[Option<&'a Value>]) -> Option<&'a Value> {
    values.iter().copied().find(|v| truthy(*v)).flatten()
}

/// The `load` message: the scene doc the web round would play (rank, shuffle, tweaks applied), as a drill item.
/// `known` is the lobby's card for the code, `shuffle` its scene's `aimShuffle` plan, `stamp` the time now.
pub fn load_message(mut doc: Value, brief: &Value, storage: &Value, known: Option<&Value>, shuffle: Option<&Value>, stamp: &str) -> Value {
    if let Some(groups) = shuffle.and_then(|s| s.get("groups")).and_then(Value::as_array) {
        let count = shuffle.and_then(|s| s.get("agentCount")).and_then(Value::as_i64).map_or(0, |n| n.clamp(0, 8));
        let groups: Vec<Value> = groups
            .iter()
            .filter_map(|g| Some(json!({ "actors": g.get("actors").filter(|a| a.is_array())?, "keepLook": truthy(g.get("keepLook")), "keepWeapon": true })))
            .collect();
        doc["aimShuffle"] = json!({ "agentCount": count, "groups": groups });
    }
    fill_replay_defaults(&mut doc);
    let code = js_string_or(brief.get("shareCode"), "");
    let kind = js_string_or(first_truthy(&[brief.get("type"), known.and_then(|k| k.get("type"))]), "aim");
    let mut item = json!({ "description": "", "sort": 0, "featured": false, "status": 1, "playCount": 0 });
    if let (Some(item), Some(known)) = (item.as_object_mut(), known.and_then(Value::as_object)) {
        item.extend(known.clone());
    }
    let created = js_string_or(known.and_then(|k| k.get("createTime")), stamp);
    let updated = js_string_or(known.and_then(|k| k.get("updateTime")), stamp);
    let name = first_truthy(&[doc.pointer("/meta/name"), brief.get("name"), known.and_then(|k| k.get("name"))]);
    item["name"] = js_string_or(name, "Drill").into();
    item["type"] = (if NATIVE_TYPES.contains(&kind.as_str()) { kind.as_str() } else { "aim" }).into();
    item["sceneKey"] = js_string_or(first_truthy(&[known.and_then(|k| k.get("sceneKey"))]), if code.is_empty() { "host" } else { &code }).into();
    item["shareCode"] = code.into();
    item["createTime"] = created.into();
    item["updateTime"] = updated.into();
    // Workshop items can carry null or odd fields; the engine needs these types or the drill fails to load.
    if !item["description"].is_string() {
        item["description"] = "".into();
    }
    for (key, default) in [("sort", 0), ("status", 1), ("playCount", 0)] {
        if !item[key].is_i64() && !item[key].is_u64() {
            item[key] = default.into();
        }
    }
    item["featured"] = (item["featured"] == true).into();
    let map = map_id(&doc, brief, known).map(str::to_string);
    let fields = item.as_object_mut().expect("item is an object");
    match map {
        Some(map) => { fields.insert("mapId".into(), map.into()); }
        None => { fields.remove("mapId"); }
    }
    for key in ["parSeconds", "docBytes"] {
        if !fields.get(key).is_some_and(Value::is_number) {
            fields.remove(key);
        }
    }
    let blocks = doc.get("blocks").and_then(Value::as_array).map_or(0, Vec::len);
    let locked = locked_agent(&doc);
    let scene = json!({ "authorNickname": "", "authorUid": "", "blockCount": blocks, "description": "", "doc": doc });
    let mut message = json!({ "type": "load", "drill": { "item": item, "scene": scene }, "storage": settings_of(storage, locked.as_deref()) });
    if let Some(aids) = brief.get("easyAids").filter(|v| v.is_boolean()) {
        message["easyAids"] = aids.clone();
    }
    message
}

/// Live Hunter replays of some published drills lack hz/playback/hold/fireWhen, which the engine needs
/// (same defaults as the Creator's studio/drill.js).
fn fill_replay_defaults(doc: &mut Value) {
    let actors = doc.get_mut("actors").and_then(Value::as_array_mut).into_iter().flatten();
    for behavior in actors.filter_map(|a| a.get_mut("behaviors")?.as_array_mut()).flatten() {
        if behavior.get("kind").and_then(Value::as_str) != Some("replay") {
            continue;
        }
        let live_num = behavior.get("live").and_then(Value::as_f64);
        let live = live_num.is_some_and(|n| n > 0.0);
        if !behavior.get("hz").and_then(Value::as_f64).is_some_and(|hz| hz > 0.0) {
            behavior["hz"] = 30.into();
        }
        if !behavior["playback"].is_string() {
            behavior["playback"] = (if live { "once" } else { "loop" }).into();
        }
        if !behavior["fireWhen"].is_string() {
            behavior["fireWhen"] = "sees".into();
        }
        if !behavior["hold"].is_string() {
            behavior["hold"] = (if live_num == Some(1.0) { "move" } else { "stop" }).into();
        }
        if !behavior["frames"].is_array() {
            behavior["frames"] = json!([]);
        }
    }
}

/// A page command (`start`, `resume`, ...) as an engine message; `None` for anything else.
pub fn command_message(kind: &str, storage: Option<&Value>, locked: Option<&str>) -> Option<Value> {
    match (kind, storage.filter(|s| s.is_object())) {
        // Resume and replay carry the current settings, so pause-menu changes apply without a restart.
        ("resume" | "replay", Some(storage)) => Some(json!({ "type": kind, "storage": settings_of(storage, locked) })),
        ("start" | "resume" | "quit-round" | "handback" | "restart", _) => Some(json!({ "type": kind })),
        // Watch bar controls: seek (seconds), speed, paused.
        ("watch-control", Some(control)) => {
            let mut message = json!({ "type": kind });
            for key in ["seek", "speed"] {
                if let Some(n) = control.get(key).and_then(Value::as_f64).filter(|n| n.is_finite()) {
                    message[key] = n.into();
                }
            }
            if let Some(paused) = control.get("paused").filter(|v| v.is_boolean()) {
                message["paused"] = paused.clone();
            }
            Some(message)
        }
        _ => None,
    }
}

/// The only storage a skin change may send: the weapon's skin key (and the Prelude Vandal's chroma).
pub fn clean_skin(weapon: &str, storage: &Value) -> Option<Value> {
    let storage = storage.as_object()?;
    if !SKIN_WEAPONS.contains(&weapon) {
        return None;
    }
    let key = format!("es-{weapon}-skin");
    let skin = storage.get(&key)?.as_str()?;
    let skin_ok = (1..=64).contains(&skin.len()) && skin.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
    if !skin_ok {
        return None;
    }
    let mut clean = Map::new();
    clean.insert(key, skin.into());
    if let (true, Some(chroma)) = (weapon == "vandal" && skin == "prelude-vandal", storage.get("es-prelude-chroma")) {
        let chroma = chroma.as_str().filter(|c| ["standard", "green", "white", "blue"].contains(c))?;
        clean.insert("es-prelude-chroma".into(), chroma.into());
    }
    storage.keys().all(|k| clean.contains_key(k)).then_some(Value::Object(clean))
}

#[cfg(test)]
#[path = "tests/round.rs"]
mod tests;
