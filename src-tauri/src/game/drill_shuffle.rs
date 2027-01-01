//! New agents, rifles and crouching for drills exported from the Creator (port of upstream
//! `app/drill-shuffle.js`). Agent and gun picks are seeded by the drill code, so every start of the
//! same drill loads the same models; who crouches changes every round.

use super::scene::{parse_doc, with_doc};
use crate::util::json::truthy;
use serde_json::Value;
use std::collections::HashSet;

const AGENTS: [&str; 29] = [
    "phoenix", "astra", "breach", "brimstone", "chamber", "clove", "cypher", "deadlock", "fade", "gekko", "harbor",
    "iso", "jett", "kayo", "killjoy", "miks", "neon", "omen", "raze", "reyna", "sage", "skye", "sova", "tejo", "veto",
    "viper", "vyse", "waylay", "yoru",
];
const RIFLES: [&str; 2] = ["vandal", "phantom"];
const DRILL_AGENTS: [&str; 1] = ["jett"];

/// The agents a drill's bots are drawn from: Jett only, unless the scene asks for `aimShuffle.agentCount` (Fracture
/// main drills: 2). Then Jett plus others, picked once per drill code so every start gets the same pair.
fn agent_pool(scene: &Value, fixed_key: Option<&str>) -> Vec<&'static str> {
    let count = scene.pointer("/aimShuffle/agentCount").and_then(Value::as_f64).map_or(0, |n| n.trunc() as i64);
    if count <= 1 {
        return DRILL_AGENTS.to_vec();
    }
    let key = fixed_key.filter(|k| !k.is_empty()).or_else(|| scene.get("shareCode").and_then(Value::as_str)).unwrap_or("");
    let others: Vec<&str> = AGENTS.iter().copied().filter(|a| *a != "jett").collect();
    let mut pool = vec!["jett"];
    pool.extend(shuffle(&others, &mut seeded(&format!("drill-agents:{key}"))));
    pool.truncate(count as usize);
    pool
}

/// Upstream's seeded generator (FNV-1a hash of the key, then a mulberry32-style step), bit for bit.
fn seeded(key: &str) -> impl FnMut() -> f64 {
    let mut h: u32 = 2_166_136_261;
    for ch in key.chars() {
        let unit = u32::from(ch.encode_utf16(&mut [0u16; 2])[0]);
        h = (h ^ unit).wrapping_mul(16_777_619);
    }
    move || {
        h = h.wrapping_add(0x6d2b_79f5);
        let mut t = (h ^ (h >> 15)).wrapping_mul(1 | h);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }
}

fn shuffle<T: Clone>(list: &[T], rnd: &mut dyn FnMut() -> f64) -> Vec<T> {
    let mut out = list.to_vec();
    for i in (1..out.len()).rev() {
        let j = (rnd() * (i + 1) as f64).floor() as usize;
        out.swap(i, j.min(i));
    }
    out
}

/// The scene with its `aimShuffle` plan applied (and removed); unchanged when it has none.
pub fn shuffle_scene(scene: Value, fixed_key: Option<&str>) -> Value {
    let Some(groups) = scene.pointer("/aimShuffle/groups").and_then(Value::as_array).cloned() else {
        return scene;
    };
    let Some(mut doc) = parse_doc(&scene) else { return scene };
    let crouch = scene.pointer("/aimShuffle/crouch").cloned();
    let mut pick: Box<dyn FnMut() -> f64> = match fixed_key.filter(|k| !k.is_empty()) {
        Some(key) => Box::new(seeded(&format!("drill-models:{key}"))),
        None => Box::new(rand::random::<f64>),
    };
    let mut random = rand::random::<f64>;
    let agents = agent_pool(&scene, fixed_key);

    let crouchable: Vec<usize> = (0..groups.len()).filter(|&i| truthy(groups[i].get("crouchable"))).collect();
    let crouch_count = crouch.as_ref().and_then(Value::as_f64).map_or(0, |n| n.max(0.0) as usize);
    let crouchers: HashSet<usize> = shuffle(&crouchable, &mut random).into_iter().take(crouch_count).collect();

    let mut bag: Vec<&str> = Vec::new();
    for (index, group) in groups.iter().enumerate() {
        let look = if truthy(group.get("keepLook")) {
            None
        } else {
            if bag.is_empty() {
                bag = shuffle(&agents, &mut pick);
            }
            bag.pop()
        };
        let weapon = (!truthy(group.get("keepWeapon"))).then(|| RIFLES[(pick() * RIFLES.len() as f64).floor() as usize % RIFLES.len()]);
        let crouch_rule = truthy(group.get("crouchable")) && crouch.as_ref().is_some_and(Value::is_number);
        let ids = group.get("actors").and_then(Value::as_array).cloned().unwrap_or_default();
        let Some(actors) = doc.get_mut("actors").and_then(Value::as_array_mut) else { continue };
        for id in &ids {
            let Some(actor) = actors.iter_mut().rev().find(|a| a.get("id") == Some(id)) else { continue };
            let Some(body) = actor.get_mut("body").and_then(Value::as_object_mut) else { continue };
            if let Some(look) = look {
                if look == "phoenix" { body.remove("look"); } else { body.insert("look".into(), look.into()); }
            }
            if let Some(weapon) = weapon {
                body.insert("weapon".into(), weapon.into());
            }
            if crouch_rule {
                if crouchers.contains(&index) {
                    body.insert("motion".into(), "crouch".into());
                } else if body.get("motion").and_then(Value::as_str) == Some("crouch") {
                    body.remove("motion");
                }
            }
        }
    }
    let mut out = with_doc(&scene, doc);
    out.remove("aimShuffle");
    Value::Object(out)
}
