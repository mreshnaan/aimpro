//! Per-drill picks from the Match lobby's bottom row (port of upstream `app/drill-tweaks.js`): round length,
//! headshots only, and for tracking drills the bot's speed, distance and movement (AIR TRACKING: speed and bot
//! count). Saved per drill in `drill-tweaks.json` and applied when the game asks for the scene.

use super::scene::{parse_doc, with_doc};
use crate::util::json::{js_number, str_field, truthy};
use serde_json::{json, Map, Value};
use std::f64::consts::PI;

pub const LENGTHS: [u32; 6] = [30, 60, 90, 120, 180, 300];
const BOT_COUNTS: [&str; 4] = ["2", "3", "4", "5"];
/// Pick keys, the choices each allows, and the choice that means "as made" (never saved).
const TRACK_PICKS: [(&str, &[&str], &str); 3] = [
    ("trSpeed", &["slow", "normal", "fast"], "normal"),
    ("trDist", &["near", "normal", "far"], "normal"),
    ("trMove", &["stopgo", "smooth", "erratic"], "stopgo"),
];
/// Where extra AIR TRACKING bots start, inside the Foundry's box (the first bot keeps its own spot).
const AIR_SPOTS: [[f64; 2]; 4] = [[-7.0, -3.0], [-3.0, 7.0], [7.0, 3.0], [-3.0, -9.0]];

/// Bot run speed in m/s (5.4 = running with a rifle).
fn track_speed(pick: &str) -> f64 {
    match pick { "slow" => 4.0, "fast" => 6.75, _ => 5.4 }
}

/// [BOT TRACKING lane distance, BOT TRACKING 360 circle radius] in metres.
fn track_distance(pick: &str) -> [f64; 2] {
    match pick { "near" => [5.0, 4.0], "far" => [12.0, 9.0], _ => [8.0, 6.0] }
}

/// Run and stop times (s) and, for 360, the chance to turn round.
fn track_move(pick: &str) -> ([f64; 2], [f64; 2], f64) {
    match pick {
        "smooth" => ([30.0, 30.0], [0.0, 0.0], 0.0),
        "erratic" => ([0.25, 0.8], [0.08, 0.3], 0.7),
        _ => ([1.0, 2.2], [0.35, 0.8], 0.5),
    }
}

/// AIR TRACKING hop speed range (m/s).
fn air_speed(pick: &str) -> [f64; 2] {
    match pick { "slow" => [7.0, 9.0], "fast" => [11.0, 14.0], _ => [9.0, 12.0] }
}

fn pair(values: [f64; 2]) -> Value {
    json!(values.map(js_number))
}

pub fn ok_code(code: &str) -> bool {
    (1..=64).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Only the valid picks that differ from the drill as made; an empty map means "as made".
pub fn clean(picks: Option<&Value>) -> Map<String, Value> {
    let mut out = Map::new();
    let Some(picks) = picks.filter(|p| p.is_object()) else { return out };
    if let Some(seconds) = picks.get("seconds").and_then(Value::as_f64).filter(|s| LENGTHS.iter().any(|&l| f64::from(l) == *s)) {
        out.insert("seconds".into(), js_number(seconds));
    }
    if picks.get("heads") == Some(&Value::Bool(true)) {
        out.insert("heads".into(), json!(true));
    }
    if let Some(bots) = picks.get("trBots").and_then(Value::as_str).filter(|b| BOT_COUNTS.contains(b)) {
        out.insert("trBots".into(), json!(bots));
    }
    for (key, choices, made) in TRACK_PICKS {
        if let Some(pick) = picks.get(key).and_then(Value::as_str).filter(|p| choices.contains(p) && p != &made) {
            out.insert(key.into(), json!(pick));
        }
    }
    out
}

/// Index of the strafe behavior of a tracking drill's one bot (lane, circle or air hops).
fn track_strafe(doc: &Value) -> Option<usize> {
    if doc.pointer("/rules/trackNoFire") != Some(&Value::Bool(true)) {
        return None;
    }
    let actors = doc.get("actors")?.as_array().filter(|a| a.len() == 1)?;
    actors[0].get("behaviors")?.as_array()?.iter().position(|b| {
        str_field(b, "kind") == "strafe" && (truthy(b.get("stopGo")) || truthy(b.get("orbit")) || truthy(b.get("airHop")))
    })
}

/// `"lane"` (BOT TRACKING), `"ring"` (360), `"air"` (AIR TRACKING) or `false`.
pub fn is_tracking(scene: Option<&Value>) -> Value {
    let doc = scene.and_then(parse_doc);
    let Some((doc, at)) = doc.as_ref().and_then(|d| Some((d, track_strafe(d)?))) else { return json!(false) };
    let strafe = &doc["actors"][0]["behaviors"][at];
    json!(if truthy(strafe.get("airHop")) { "air" } else if truthy(strafe.get("orbit")) { "ring" } else { "lane" })
}

/// Headshots only is for Aim Rush and Aim Reflex drills, not map drills.
fn heads_allowed(scene: &Value, doc: &Value) -> bool {
    let map = doc.pointer("/environment/map").and_then(Value::as_str).unwrap_or("");
    let name = str_field(scene, "name").to_lowercase();
    let named = ["aim rush", "aim reflex"].iter().any(|prefix| {
        name.strip_prefix(prefix).is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
    });
    map.starts_with("aimrush") || map.starts_with("fastreflex") || named
}

/// The spawner that places the bot (by actor template id).
fn spawner_of(doc: &Value, actor_id: &Value) -> Option<usize> {
    doc.get("spawners")?.as_array()?.iter().position(|s| s.get("actorTemplateId") == Some(actor_id) && truthy(s.get("position")))
}

/// Every smoke stays up until the round ends, whatever round length is picked (the game allows 1800 s).
fn smoke_to_round_end(doc: &mut Value) -> bool {
    let duration = doc.pointer("/rules/duration").and_then(Value::as_f64).filter(|d| *d > 0.0).unwrap_or(1800.0);
    let Some(props) = doc.get_mut("props").and_then(Value::as_array_mut) else { return false };
    let mut changed = false;
    for smoke in props.iter_mut().filter(|p| str_field(p, "kind") == "smoke") {
        let at = smoke.get("at").and_then(Value::as_f64).unwrap_or(0.0);
        let need = (duration - at + 1.0).clamp(1.0, 1800.0);
        if !smoke.get("life").and_then(Value::as_f64).is_some_and(|life| life >= need) {
            smoke["life"] = js_number(need);
            changed = true;
        }
    }
    changed
}

/// The floor strips follow the Distance pick: the lane strip moves to the bot's line.
fn move_lane(doc: &mut Value, z: f64) {
    for block in doc.get_mut("blocks").and_then(Value::as_array_mut).into_iter().flatten() {
        if str_field(block, "id") == "lane" && block.get("position").is_some_and(Value::is_object) {
            block["position"]["z"] = js_number(z);
        }
    }
}

/// The 360 ring strips are laid again round the new circle (same count and angles, longer with the circle).
fn move_ring(doc: &mut Value, center: [f64; 2], radius: f64) {
    let is_ring = |b: &Value| {
        let id = str_field(b, "id");
        id.strip_prefix("ring-").is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
            && truthy(b.get("position")) && truthy(b.get("size"))
    };
    let Some(blocks) = doc.get_mut("blocks").and_then(Value::as_array_mut) else { return };
    let count = blocks.iter().filter(|b| is_ring(b)).count() as f64;
    for block in blocks.iter_mut().filter(|b| is_ring(b)) {
        let (x, z) = (block["position"]["x"].as_f64().unwrap_or(0.0), block["position"]["z"].as_f64().unwrap_or(0.0));
        let angle = (z - center[1]).atan2(x - center[0]);
        block["position"]["x"] = js_number(center[0] + radius * angle.cos());
        block["position"]["z"] = js_number(center[1] + radius * angle.sin());
        block["size"]["x"] = js_number(2.0 * PI * radius / count + 0.02);
    }
}

/// AIR TRACKING: only the hop speed and the number of bots change.
fn apply_air(doc: &mut Value, picks: &Map<String, Value>, at: usize) {
    if let Some(speed) = picks.get("trSpeed").and_then(Value::as_str) {
        let strafe = &mut doc["actors"][0]["behaviors"][at];
        strafe["airHop"]["speed"] = pair(air_speed(speed));
        strafe["speed"] = pair(air_speed(speed));
    }
    let bots = picks.get("trBots").and_then(Value::as_str).and_then(|b| b.parse::<usize>().ok()).unwrap_or(1);
    let Some(index) = spawner_of(doc, &doc["actors"][0]["id"].clone()).filter(|_| bots > 1) else { return };
    let spawner = doc["spawners"][index].clone();
    let id = crate::util::json::js_string_or(spawner.get("id"), "undefined");
    let name = crate::util::json::js_string_or(spawner.get("name"), "Bot");
    for (i, [x, z]) in AIR_SPOTS.iter().enumerate().take(bots - 1) {
        let mut copy = spawner.clone();
        copy["id"] = json!(format!("{id}-x{}", i + 1));
        copy["name"] = json!(format!("{name} {}", i + 2));
        copy["position"]["x"] = js_number(*x);
        copy["position"]["z"] = js_number(*z);
        if let Some(list) = doc["spawners"].as_array_mut() { list.push(copy); }
    }
}

/// BOT TRACKING (lane) and BOT TRACKING 360 (circle): speed, distance and movement.
fn apply_tracking(doc: &mut Value, picks: &Map<String, Value>, at: usize) {
    let pick = |key: &str| picks.get(key).and_then(Value::as_str);
    let spawner = spawner_of(doc, &doc["actors"][0]["id"].clone());
    let strafe = &mut doc["actors"][0]["behaviors"][at];
    if let Some(speed) = pick("trSpeed") {
        strafe["speed"] = pair([track_speed(speed); 2]);
    }
    let movement = pick("trMove").map(track_move);
    if truthy(strafe.get("orbit")) {
        if let Some((run, stop, flip)) = movement {
            strafe["orbit"]["move"] = pair(run);
            strafe["orbit"]["stop"] = pair(stop);
            strafe["orbit"]["flip"] = js_number(flip);
        }
        let center = strafe.pointer("/orbit/center").map(|c| [c["x"].as_f64(), c["z"].as_f64()]);
        let (Some(distance), Some([Some(cx), Some(cz)])) = (pick("trDist"), center) else { return };
        let radius = track_distance(distance)[1];
        strafe["orbit"]["radius"] = js_number(radius);
        if let Some(i) = spawner {
            doc["spawners"][i]["position"]["x"] = js_number(cx);
            doc["spawners"][i]["position"]["z"] = js_number(cz - radius);
        }
        move_ring(doc, [cx, cz], radius);
    } else {
        if let Some((run, stop, _)) = movement {
            strafe["stopGo"] = json!({ "move": pair(run), "stop": pair(stop) });
        }
        let Some(distance) = pick("trDist") else { return };
        let z = -track_distance(distance)[0];
        if let Some(i) = spawner {
            doc["spawners"][i]["position"]["z"] = js_number(z);
        }
        move_lane(doc, z);
    }
}

/// The scene with the drill's picks applied (smokes always last the whole round).
pub fn apply(scene: Value, picks: Option<&Value>) -> Value {
    let picks = clean(picks);
    let Some(mut doc) = parse_doc(&scene) else { return scene };
    if !doc.get("rules").is_some_and(Value::is_object) {
        return scene;
    }
    if picks.is_empty() {
        return if smoke_to_round_end(&mut doc) { Value::Object(with_doc(&scene, doc)) } else { scene };
    }
    if let Some(seconds) = picks.get("seconds") {
        doc["rules"]["duration"] = seconds.clone();
    }
    smoke_to_round_end(&mut doc);
    if picks.contains_key("heads") && heads_allowed(&scene, &doc) {
        doc["rules"]["headshotOnly"] = json!(true);
    }
    let tracking = ["trSpeed", "trDist", "trMove", "trBots"].iter().any(|k| picks.contains_key(*k));
    if let Some(at) = track_strafe(&doc).filter(|_| tracking) {
        if truthy(doc["actors"][0]["behaviors"][at].get("airHop")) {
            apply_air(&mut doc, &picks, at);
        } else {
            apply_tracking(&mut doc, &picks, at);
        }
    }
    Value::Object(with_doc(&scene, doc))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_keeps_only_valid_changes() {
        let picks = json!({ "seconds": 60, "heads": true, "trSpeed": "normal", "trMove": "erratic", "trBots": "9", "x": 1 });
        assert_eq!(Value::Object(clean(Some(&picks))), json!({ "seconds": 60, "heads": true, "trMove": "erratic" }));
        assert!(clean(Some(&json!({ "seconds": 45 }))).is_empty());
    }

    #[test]
    fn lane_drill_gets_speed_and_distance() {
        let doc = json!({
            "rules": { "trackNoFire": true },
            "actors": [{ "id": "a1", "behaviors": [{ "kind": "strafe", "stopGo": { "move": [1, 2] } }] }],
            "spawners": [{ "actorTemplateId": "a1", "position": { "x": 0, "z": -8 } }],
            "blocks": [{ "id": "lane", "position": { "z": -8 } }],
        });
        let scene = json!({ "doc": doc.to_string() });
        assert_eq!(is_tracking(Some(&scene)), json!("lane"));
        let out = parse_doc(&apply(scene, Some(&json!({ "trSpeed": "fast", "trDist": "far", "seconds": 30 })))).unwrap();
        assert_eq!(out["actors"][0]["behaviors"][0]["speed"], json!([6.75, 6.75]));
        assert_eq!(out["spawners"][0]["position"]["z"], json!(-12));
        assert_eq!(out["blocks"][0]["position"]["z"], json!(-12));
        assert_eq!(out["rules"]["duration"], json!(30));
    }

    #[test]
    fn smokes_last_the_round() {
        let scene = json!({ "doc": { "rules": { "duration": 60 }, "props": [{ "kind": "smoke", "at": 10, "life": 15 }] } });
        let out = apply(scene, None);
        assert_eq!(out["doc"]["props"][0]["life"], json!(51));
    }
}
