//! Enemy rank for a drill (port of upstream `app/enemy-rank.js`). A rank sets how fast and how
//! accurately every bot shoots back; higher ranks also make dying end the round and refill HP.

use super::scene::{bots, bots_mut, parse_doc, with_doc};
use crate::util::json::{js_number, truthy};
use serde_json::{json, Value};

pub struct Shooting {
    pub reaction: [f64; 2],
    pub error: f64,
    pub heads: bool,
}

pub struct Rank {
    pub id: &'static str,
    pub name: &'static str,
    pub shooting: Option<Shooting>,
    pub color: &'static str,
}

const fn rank(id: &'static str, name: &'static str, reaction: [f64; 2], error: f64, heads: bool, color: &'static str) -> Rank {
    Rank { id, name, shooting: Some(Shooting { reaction, error, heads }), color }
}

pub const RANKS: [Rank; 10] = [
    Rank { id: "off", name: "Don't shoot", shooting: None, color: "#8b909a" },
    rank("iron", "Iron", [0.9, 1.1], 9.0, false, "#8d8d8d"),
    rank("bronze", "Bronze", [0.75, 0.9], 7.0, false, "#c08552"),
    rank("silver", "Silver", [0.6, 0.75], 5.5, false, "#c9d2d6"),
    rank("gold", "Gold", [0.5, 0.62], 4.5, false, "#e8b84a"),
    rank("platinum", "Platinum", [0.42, 0.52], 3.5, true, "#3fb6c8"),
    rank("diamond", "Diamond", [0.34, 0.44], 2.8, true, "#c07fe6"),
    rank("ascendant", "Ascendant", [0.28, 0.36], 2.2, true, "#3fc07a"),
    rank("immortal", "Immortal", [0.22, 0.3], 1.6, true, "#e0475e"),
    rank("radiant", "Radiant", [0.17, 0.23], 1.1, true, "#ffe08a"),
];
const HEAL_FROM: &str = "immortal";
const HEAL_FROM_HOLD_SITE: &str = "diamond";

fn index_of(id: &str) -> Option<usize> {
    RANKS.iter().position(|r| r.id == id)
}

pub fn is_rank(id: Option<&str>) -> bool {
    id.and_then(index_of).is_some()
}

fn is_shooter(behavior: &Value) -> bool {
    behavior.get("kind").and_then(Value::as_str) == Some("shooter")
}

/// The rank closest to how the drill's bots already shoot (most common wins, ties go higher).
#[allow(clippy::neg_cmp_op_on_partial_ord)] // NaN-aware comparison, see below
pub fn default_rank(doc: &Value) -> &'static str {
    let mut counts = [0usize; RANKS.len()];
    for bot in bots(doc) {
        let behaviors = bot.get("behaviors").and_then(Value::as_array).into_iter().flatten();
        for behavior in behaviors.filter(|b| is_shooter(b)) {
            let mid = match behavior.get("reaction").and_then(Value::as_array) {
                Some(r) => (r.first().and_then(Value::as_f64).unwrap_or(f64::NAN) + r.get(1).and_then(Value::as_f64).unwrap_or(f64::NAN)) / 2.0,
                None => 0.5,
            };
            let heads = behavior.get("difficulty").and_then(Value::as_str) == Some("hard");
            let best = RANKS.iter().enumerate().filter_map(|(i, r)| {
                let s = r.shooting.as_ref()?;
                let distance = ((s.reaction[0] + s.reaction[1]) / 2.0 - mid).abs() + if s.heads == heads { 0.0 } else { 0.03 };
                Some((i, distance))
            // Strictly smaller wins and NaN never does, exactly as `d < bestD` upstream.
            }).fold(None::<(usize, f64)>, |best, (i, d)| match best {
                Some((_, bd)) if !(d < bd) => best,
                _ if d.is_nan() => best,
                _ => Some((i, d)),
            });
            if let Some((i, _)) = best {
                counts[i] += 1;
            }
        }
    }
    let (mut pick, mut most) = (0usize, 0usize);
    for (i, &count) in counts.iter().enumerate() {
        if count > most || (count == most && count > 0 && i > pick) {
            pick = i;
            most = count;
        }
    }
    RANKS[pick].id
}

fn shooter(id: &str, old: Option<&Value>) -> Value {
    let s = RANKS[index_of(id).expect("valid rank")].shooting.as_ref().expect("shooting rank");
    let field = |key: &str| old.and_then(|o| o.get(key)).filter(|v| truthy(Some(v))).cloned();
    json!({
        "kind": "shooter", "difficulty": if s.heads { "hard" } else { "easy" }, "reaction": s.reaction.map(js_number),
        "cadence": "weapon", "aimErrorDeg": js_number(s.error),
        "maxRangeM": field("maxRangeM").unwrap_or(json!(80)),
        "engage": field("engage").unwrap_or(json!("stop")),
        "resumeDelay": old.and_then(|o| o.get("resumeDelay")).filter(|v| v.is_array()).cloned().unwrap_or(json!([0.4, 0.8])),
    })
}

/// A copy of the document with every bot's shooting replaced by the rank's.
pub fn apply_rank(doc: &Value, id: &str) -> Value {
    let mut out = doc.clone();
    for bot in bots_mut(&mut out) {
        if !truthy(bot.get("behaviors")) {
            bot["behaviors"] = json!([]);
        }
        let Some(list) = bot["behaviors"].as_array_mut() else { continue };
        let at = list.iter().position(is_shooter);
        let old = at.map(|i| list.remove(i));
        if id != "off" {
            list.insert(at.unwrap_or(list.len()), shooter(id, old.as_ref()));
        }
    }
    out
}

/// `{ eligible, made, rank }` for a lobby card.
pub fn info(scene: &Value, picked: Option<&str>) -> Value {
    match parse_doc(scene) {
        Some(doc) if !bots(&doc).is_empty() => {
            let made = default_rank(&doc);
            let rank = picked.filter(|p| is_rank(Some(p))).unwrap_or(made);
            json!({ "eligible": true, "made": made, "rank": rank })
        }
        _ => json!({ "eligible": false }),
    }
}

/// Hold-site drills (4–5 bots on a real map) refill HP from a lower rank.
pub fn is_hold_site(scene: &Value, kind: Option<&str>) -> bool {
    let named_hold = scene.get("name").and_then(Value::as_str).is_some_and(|n| n.to_lowercase().contains("hold"));
    if !named_hold && kind != Some("hold") {
        return false;
    }
    let Some(doc) = parse_doc(scene) else { return false };
    match doc.pointer("/environment/map").and_then(Value::as_str) {
        Some(map) if !map.is_empty() && map != "range" => {}
        _ => return false,
    }
    let groups = scene.pointer("/aimShuffle/groups").and_then(Value::as_array);
    let count = groups.map_or_else(|| bots(&doc).len(), Vec::len);
    (4..=5).contains(&count)
}

pub fn heal_from(scene: &Value, kind: Option<&str>) -> &'static str {
    if is_hold_site(scene, kind) { HEAL_FROM_HOLD_SITE } else { HEAL_FROM }
}

/// Death ends the round on every rank; high ranks refill HP on a kill. Returns whether it changed.
fn rank_rules(doc: &mut Value, id: &str, hold_site: bool, own_drill: bool) -> bool {
    if id == "off" || own_drill {
        return false;
    }
    if !doc.get("rules").is_some_and(Value::is_object) {
        doc["rules"] = json!({});
    }
    let rules = doc["rules"].as_object_mut().expect("rules object");
    let snapshot = |r: &serde_json::Map<String, Value>| ["playerDeath", "healOnKill", "healAmount"].map(|k| r.get(k).cloned());
    let before = snapshot(rules);
    let threshold = index_of(if hold_site { HEAL_FROM_HOLD_SITE } else { HEAL_FROM });
    rules.insert("playerDeath".into(), json!("endRound"));
    if index_of(id) >= threshold {
        rules.insert("healOnKill".into(), json!(true));
    } else {
        rules.remove("healOnKill");
    }
    rules.remove("healAmount");
    snapshot(rules) != before
}

/// The scene as the game should load it with the picked (or the drill's own) rank.
pub fn scene_with_rank(scene: Value, picked: Option<&str>, hold_site: Option<bool>, own_drill: bool) -> Value {
    let Some(doc) = parse_doc(&scene) else { return scene };
    if bots(&doc).is_empty() {
        return scene;
    }
    let hold_site = hold_site.unwrap_or_else(|| is_hold_site(&scene, None));
    let made = default_rank(&doc);
    let id = picked.filter(|p| is_rank(Some(p))).unwrap_or(made);
    let mut next = if id == made { doc } else { apply_rank(&doc, id) };
    if !rank_rules(&mut next, id, hold_site, own_drill) && id == made {
        return scene;
    }
    let mut out = with_doc(&scene, next);
    if id != made {
        let hash = scene.get("sceneHash").and_then(Value::as_str).filter(|h| !h.is_empty()).unwrap_or("scene");
        out.insert("sceneHash".into(), json!(format!("{hash}-r{id}")));
    }
    Value::Object(out)
}

/// The rank list the lobby cards show.
pub fn rank_list() -> Value {
    Value::Array(RANKS.iter().map(|r| json!({
        "id": r.id, "name": r.name, "color": r.color,
        "reaction": r.shooting.as_ref().map(|s| json!(s.reaction.map(js_number))),
        "heads": r.shooting.as_ref().is_some_and(|s| s.heads),
    })).collect())
}
