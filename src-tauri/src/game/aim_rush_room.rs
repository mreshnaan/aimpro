//! Aim Rush bot count and Mirror mode (port of upstream `app/aim-rush-room.js`). The Aim Rush cards get a
//! BOTS < n > row (1 to 5) and a Mirror switch, saved per card in `aim-rush-room.json`. The cards are made with
//! 5 bots; fewer bots drop dispatchers. Mirror turns each hunter bot into one that copies the player's movement
//! turned around (like CS2's bot_mimic) and only fires while the player fires.

use super::scene::{parse_doc, with_doc};
use crate::util::json::{str_field, truthy};
use serde_json::{json, Map, Value};
use std::collections::HashSet;

const CARDS: [&str; 3] = ["a17a005000000110", "a17a005000000120", "a17a008000000120"];
pub const MADE: u64 = 5;
pub const MAX: u64 = 5;
/// Hunter replay settings that do not apply to a mirror bot.
const HUNTER_KEYS: [&str; 12] = [
    "hold", "runSpeed", "holdRange", "jiggle", "closeRange", "fight", "peekFrom", "peekDir", "peekDist", "gridKey",
    "leakRange", "leakBox",
];

pub fn is_card(code: &str) -> bool {
    CARDS.contains(&code)
}

/// `{ bots, mirror }`, with the card as made for anything invalid.
pub fn clean(picks: Option<&Value>) -> Value {
    let object = picks.filter(|p| p.is_object());
    let count = object.map_or(picks, |p| p.get("bots")).and_then(Value::as_f64);
    let bots = count.filter(|n| n.fract() == 0.0 && (1.0..=MAX as f64).contains(n)).map_or(MADE, |n| n as u64);
    json!({ "bots": bots, "mirror": object.and_then(|p| p.get("mirror")) == Some(&Value::Bool(true)) })
}

/// Hunter replay (live 2) becomes a Mirror bot (live 1), keeping its spot, boxes and bounds.
fn mirror_bot(actor: &mut Value) {
    for behavior in actor.get_mut("behaviors").and_then(Value::as_array_mut).into_iter().flatten() {
        if str_field(behavior, "kind") != "replay" || behavior.get("live") != Some(&json!(2)) {
            continue;
        }
        let Some(fields) = behavior.as_object_mut() else { continue };
        for key in HUNTER_KEYS {
            fields.remove(key);
        }
        let mirror = json!({ "live": 1, "mimic": 1, "fireWhen": "sees", "hold": "move", "tx": 0, "tz": 1, "side": -1,
            "depth": -1, "lag": 0, "reach": 1, "maxSpeed": 14 });
        fields.extend(mirror.as_object().cloned().unwrap_or_default());
    }
}

/// Fewer dispatchers than the card was made with (each keeps its own bot), every wave sending all of them.
/// Upstream can also add copies past the card's own bots, but with `MAX == MADE` that never happens.
fn keep_bots(doc: &mut Value, count: usize) {
    let dispatchers: Vec<Value> = doc["dispatchers"].as_array().cloned().unwrap_or_default();
    let kept: Vec<Value> = dispatchers.into_iter().take(count).collect();
    let ids: Vec<Value> = kept.iter().map(|d| d["id"].clone()).collect();
    for plan in doc.pointer_mut("/waves/plans").and_then(Value::as_array_mut).into_iter().flatten() {
        let Some(bots) = plan.get("bots").and_then(Value::as_array) else { continue };
        let at = bots.first().and_then(|b| b.get("at")).cloned().unwrap_or(json!(0));
        plan["bots"] = Value::Array(ids.iter().map(|d| json!({ "d": d, "at": at })).collect());
    }
    let used: HashSet<&str> = kept.iter()
        .flat_map(|d| d.get("routes").and_then(Value::as_array).into_iter().flatten())
        .filter_map(|r| r.get("templateId").and_then(Value::as_str))
        .collect();
    let actors: Vec<Value> = doc["actors"].as_array().cloned().unwrap_or_default();
    doc["actors"] = Value::Array(actors.into_iter().filter(|a| used.contains(str_field(a, "id"))).collect());
    doc["dispatchers"] = Value::Array(kept);
}

/// The card's scene with the picked bot count and Mirror applied.
pub fn apply(scene: Value, picks: Option<&Value>) -> Value {
    let picks = clean(picks);
    let count = picks["bots"].as_u64().unwrap_or(MADE);
    let mirror = picks["mirror"] == json!(true);
    if count == MADE && !mirror {
        return scene;
    }
    let Some(mut doc) = parse_doc(&scene) else { return scene };
    let has_dispatchers = doc.get("dispatchers").and_then(Value::as_array).is_some_and(|d| !d.is_empty());
    if !has_dispatchers || !doc.pointer("/waves/plans").is_some_and(Value::is_array) {
        return scene;
    }
    keep_bots(&mut doc, count as usize);
    if mirror {
        doc["actors"].as_array_mut().into_iter().flatten().for_each(mirror_bot);
    }
    let hash = scene.get("sceneHash").filter(|h| truthy(Some(h))).and_then(Value::as_str).unwrap_or("scene");
    let suffix = format!("{}{}", if count == MADE { String::new() } else { format!("-b{count}") }, if mirror { "-m" } else { "" });
    let mut out: Map<String, Value> = with_doc(&scene, doc);
    out.insert("sceneHash".into(), json!(format!("{hash}{suffix}")));
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card() -> Value {
        let dispatchers: Vec<Value> = (1..=5).map(|i| json!({ "id": format!("d{i}"), "routes": [{ "templateId": format!("a{i}") }] })).collect();
        let actors: Vec<Value> = (1..=5).map(|i| json!({ "id": format!("a{i}"), "behaviors": [{ "kind": "replay", "live": 2, "hold": "x" }] })).collect();
        let doc = json!({ "dispatchers": dispatchers, "actors": actors, "waves": { "plans": [{ "bots": [{ "d": "d1", "at": 3 }] }] } });
        json!({ "sceneHash": "h", "doc": doc.to_string() })
    }

    #[test]
    fn clean_falls_back_to_the_card_as_made() {
        assert_eq!(clean(Some(&json!({ "bots": 9 }))), json!({ "bots": 5, "mirror": false }));
        assert_eq!(clean(Some(&json!({ "bots": 2, "mirror": true }))), json!({ "bots": 2, "mirror": true }));
    }

    #[test]
    fn fewer_bots_and_mirror() {
        let out = apply(card(), Some(&json!({ "bots": 2, "mirror": true })));
        let doc = parse_doc(&out).unwrap();
        assert_eq!(out["sceneHash"], json!("h-b2-m"));
        assert_eq!(doc["dispatchers"].as_array().unwrap().len(), 2);
        assert_eq!(doc["actors"].as_array().unwrap().len(), 2);
        assert_eq!(doc["waves"]["plans"][0]["bots"], json!([{ "d": "d1", "at": 3 }, { "d": "d2", "at": 3 }]));
        assert_eq!(doc["actors"][0]["behaviors"][0]["live"], json!(1));
        assert!(doc["actors"][0]["behaviors"][0].get("hold") == Some(&json!("move")));
    }

    #[test]
    fn card_as_made_is_unchanged() {
        assert_eq!(apply(card(), None), card());
    }
}
