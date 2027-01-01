//! What a drill looks like from above, for the Match lobby's flat map (port of upstream `app/drill-plan.js`):
//! bot spots and their way, player starts, how many bots at once, round time and weapon, in world metres (x, z).

use super::arenas::arenas;
use super::scene::parse_doc;
use crate::util::json::{js_number, str_field, truthy};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub(super) type Point = [f64; 2];

/// `Math.round(n * 100) / 100` (JavaScript rounds halves up, also for negative numbers).
pub(super) fn r2(n: f64) -> f64 {
    (n * 100.0 + 0.5).floor() / 100.0
}

fn num(value: Option<&Value>) -> Option<f64> {
    value.and_then(Value::as_f64).filter(|n| n.is_finite())
}

fn xz(position: Option<&Value>) -> Option<Point> {
    let p = position?;
    Some([num(p.get("x"))?, num(p.get("z"))?])
}

fn points(list: &[Point]) -> Value {
    Value::Array(list.iter().map(|p| json!([js_number(p[0]), js_number(p[1])])).collect())
}

fn numbers(list: &[f64]) -> Value {
    Value::Array(list.iter().map(|&n| js_number(n)).collect())
}

/// Ramer-Douglas-Peucker: a recorded bot walks in hundreds of tiny steps.
fn simplify(pts: &[Point], tolerance: f64) -> Vec<Point> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let (a, b) = (pts[0], pts[pts.len() - 1]);
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    let len = dx.hypot(dz);
    let (mut far, mut at) = (0.0, 0);
    for (i, p) in pts.iter().enumerate().take(pts.len() - 1).skip(1) {
        let d = if len > 1e-6 { (dz * (p[0] - a[0]) - dx * (p[1] - a[1])).abs() / len } else { (p[0] - a[0]).hypot(p[1] - a[1]) };
        if d > far { far = d; at = i; }
    }
    if far <= tolerance {
        return vec![a, b];
    }
    let mut out = simplify(&pts[..=at], tolerance);
    out.pop();
    out.extend(simplify(&pts[at..], tolerance));
    out
}

/// A peeker jiggles around its spot for a long time: its way out to the farthest point says it all.
fn way_out(pts: &[Point]) -> Vec<Point> {
    let (mut far, mut at) = (0.0, 0);
    for (i, p) in pts.iter().enumerate() {
        let d = (p[0] - pts[0][0]).hypot(p[1] - pts[0][1]);
        if d > far { far = d; at = i; }
    }
    if far < 0.8 { vec![pts[0]] } else { simplify(&pts[..=at], 0.5) }
}

/// Convex hull (monotone chain).
fn hull(pts: &[Point]) -> Vec<Point> {
    let mut sorted = pts.to_vec();
    sorted.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    if sorted.len() < 3 {
        return sorted;
    }
    let half = |list: &mut dyn Iterator<Item = Point>| {
        let mut h: Vec<Point> = Vec::new();
        for q in list {
            while h.len() > 1 {
                let (p1, p2) = (h[h.len() - 2], h[h.len() - 1]);
                if (p2[0] - p1[0]) * (q[1] - p1[1]) - (p2[1] - p1[1]) * (q[0] - p1[0]) > 0.0 { break; }
                h.pop();
            }
            h.push(q);
        }
        h.pop();
        h
    };
    let mut out = half(&mut sorted.iter().copied());
    out.extend(half(&mut sorted.iter().rev().copied()));
    out
}

fn inside(poly: &[Point], q: Point) -> bool {
    poly.iter().enumerate().all(|(i, a)| {
        let b = poly[(i + 1) % poly.len()];
        (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]) >= -0.3
    })
}

/// The floor of an arena made of blocks: what its walls enclose, or a padded rectangle if someone stands outside.
fn floor_of(boxes: &[[f64; 5]], people: &[Point]) -> Vec<Point> {
    if boxes.is_empty() && people.is_empty() {
        return Vec::new();
    }
    let corners: Vec<Point> = boxes.iter().flat_map(|&[x, z, w, d, yaw]| {
        [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|[i, k]| {
            let (lx, lz, c, s) = (i * w / 2.0, k * d / 2.0, yaw.cos(), yaw.sin());
            [x + lx * c + lz * s, z - lx * s + lz * c]
        })
    }).collect();
    let h = hull(&corners);
    if h.len() > 2 && people.iter().all(|&q| inside(&h, q)) {
        return h.iter().map(|q| [r2(q[0]), r2(q[1])]).collect();
    }
    let all: Vec<Point> = corners.iter().chain(people).copied().collect();
    let min = |k: usize| r2(all.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min) - 4.0);
    let max = |k: usize| r2(all.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max) + 4.0);
    let (x0, x1, z0, z1) = (min(0), max(0), min(1), max(1));
    vec![[x0, z0], [x1, z0], [x1, z1], [x0, z1]]
}

/// Each bot's way (or spot), drawn once per actor template.
fn bot_ways(doc: &Value) -> (Vec<Vec<Point>>, bool) {
    let mut places: HashMap<String, Vec<Point>> = HashMap::new();
    let mut put = |id: Option<&Value>, p: Option<&Value>| {
        if let (Some(id), Some(point)) = (id.and_then(Value::as_str).filter(|i| !i.is_empty()), xz(p)) {
            places.entry(id.to_string()).or_default().push([r2(point[0]), r2(point[1])]);
        }
    };
    let list = |key: &str| doc.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    for s in doc.get("spawners").and_then(Value::as_array).into_iter().flatten() {
        put(s.get("actorTemplateId"), s.get("position"));
    }
    for d in doc.get("dispatchers").and_then(Value::as_array).into_iter().flatten() {
        for r in d.get("routes").and_then(Value::as_array).into_iter().flatten().filter(|r| truthy(r.get("at"))) {
            put(r.get("templateId"), r.get("at"));
        }
    }
    let (mut bots, mut people) = (Vec::new(), false);
    for actor in list("actors").iter().filter(|a| truthy(a.get("body"))) {
        people |= actor.pointer("/body/shape").and_then(Value::as_str) == Some("humanoid");
        let acts = actor.get("behaviors").and_then(Value::as_array).cloned().unwrap_or_default();
        let replay = acts.iter().find(|b| str_field(b, "kind") == "replay" && b.get("frames").and_then(Value::as_array).is_some_and(|f| f.len() >= 6));
        let walk = acts.iter().find(|b| b.get("waypoints").and_then(Value::as_array).is_some_and(|w| !w.is_empty()));
        let way = if let Some(replay) = replay {
            let frames = replay["frames"].as_array().cloned().unwrap_or_default();
            let pts: Vec<Point> = frames.chunks_exact(6).filter_map(|f| Some([r2(num(f.first())?), r2(num(f.get(2))?)])).collect();
            (!pts.is_empty()).then(|| simplify(&pts, 0.9))
        } else {
            let pts: Vec<Point> = walk.and_then(|w| w["waypoints"].as_array()).into_iter().flatten()
                .filter_map(|w| xz(Some(w))).map(|p| [r2(p[0]), r2(p[1])]).collect();
            (!pts.is_empty()).then(|| way_out(&pts))
        };
        let spots = places.get(str_field(actor, "id"));
        match (way, spots) {
            (Some(way), _) if way.len() > 1 => bots.push(way.into_iter().take(200).collect()),
            (_, Some(spots)) => bots.extend(spots.iter().map(|&p| vec![p])),
            (Some(way), None) => bots.push(way),
            (None, None) => {}
        }
    }
    (bots, people)
}

/// How many bots are out at once: fixed spawners (or the random pick of them) plus what the dispatchers keep alive.
fn at_once(doc: &Value) -> f64 {
    let alive = |x: &Value| num(x.get("maxAlive")).map_or(0.0, f64::trunc).max(1.0);
    let pick = doc.pointer("/rules/spawnerPick");
    let pool: HashSet<&str> = pick.and_then(|p| p.get("pool")).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    let spawners = doc.get("spawners").and_then(Value::as_array).into_iter().flatten();
    let fixed: f64 = spawners.filter(|s| !pool.contains(str_field(s, "id"))).map(alive).sum();
    let sent: f64 = doc.get("dispatchers").and_then(Value::as_array).into_iter().flatten().map(alive).sum();
    let picked = pick.and_then(|p| num(p.get("count"))).filter(|c| *c != 0.0)
        .map_or(0.0, |count| count.min(if pool.is_empty() { count } else { pool.len() as f64 }));
    fixed + picked + sent
}

/// Player starts as [x, z, yaw], one per whole-metre spot.
fn starts(doc: &Value) -> Vec<[f64; 3]> {
    let mut seen = HashSet::new();
    let spawns = std::iter::once(doc.get("playerSpawn")).chain(doc.get("playerSpawns").and_then(Value::as_array).into_iter().flatten().map(Some));
    spawns.flatten().filter_map(|s| {
        let [x, z] = xz(s.get("position"))?;
        seen.insert(format!("{},{}", (x + 0.5).floor(), (z + 0.5).floor()))
            .then(|| [r2(x), r2(z), r2(num(s.get("yaw")).unwrap_or(0.0))])
    }).collect()
}

/// Blocks at body height, for a drill on an empty floor (no minimap).
fn body_height_blocks(doc: &Value) -> Vec<[f64; 5]> {
    doc.get("blocks").and_then(Value::as_array).into_iter().flatten().filter_map(|b| {
        let (p, s) = (b.get("position")?, b.get("size")?);
        let (sx, sz) = (num(s.get("x"))?, num(s.get("z"))?);
        let (y, sy) = (p.get("y").and_then(Value::as_f64).unwrap_or(f64::NAN), num(s.get("y")).unwrap_or(0.0));
        let at_body = y + sy / 2.0 > 0.6 && y - sy / 2.0 < 1.9 && !(sx > 30.0 && sz > 30.0);
        let [x, z] = [p.get("x").and_then(Value::as_f64).unwrap_or(f64::NAN), p.get("z").and_then(Value::as_f64).unwrap_or(f64::NAN)];
        at_body.then(|| [r2(x), r2(z), r2(sx), r2(sz), r2(num(b.get("rotationY")).unwrap_or(0.0))])
    }).take(400).collect()
}

/// The plan of a scene; `None` when it has no document.
pub fn plan(scene: &Value, studio: &Path) -> Option<Value> {
    let doc = parse_doc(scene)?;
    let (bots, people) = bot_ways(&doc);
    let starts = starts(&doc);
    let map = doc.pointer("/environment/map").and_then(Value::as_str).filter(|m| !m.is_empty());
    let arena = map.and_then(|m| arenas(studio).get(m));
    let boxes = match (arena, map) {
        (Some(a), _) => a.boxes.clone(),
        (None, Some(_)) => Vec::new(),
        (None, None) => body_height_blocks(&doc),
    };
    let floor = match (arena, map) {
        (Some(a), _) => a.floor.clone(),
        (None, Some(_)) => Vec::new(),
        (None, None) => {
            let people_at: Vec<Point> = bots.iter().flatten().copied().chain(starts.iter().map(|s| [s[0], s[1]])).collect();
            floor_of(&boxes, &people_at)
        }
    };
    let count = at_once(&doc);
    let spots = bots.len() as f64;
    let rules = doc.get("rules");
    Some(json!({
        "map": if arena.is_some() { None } else { map },
        "bots": bots.iter().map(|b| points(b)).collect::<Vec<_>>(),
        "starts": starts.iter().map(|s| numbers(s)).collect::<Vec<_>>(),
        "boxes": boxes.iter().map(|b| numbers(b)).collect::<Vec<_>>(),
        "floor": points(&floor),
        "holes": arena.map_or_else(Vec::new, |a| a.holes.iter().map(|h| numbers(h)).collect()),
        "people": people,
        "count": js_number((if count != 0.0 { count } else { spots }).min(spots.max(1.0))),
        "spots": bots.len(),
        "moving": bots.iter().any(|b| b.len() > 1),
        "seconds": num(rules.and_then(|r| r.get("duration"))).map(js_number),
        "weapon": rules.and_then(|r| r.get("weapon")).filter(|w| truthy(Some(w))),
        "buy": truthy(rules) && rules.and_then(|r| r.get("buyMenu")) != Some(&Value::Bool(false))
            && rules.and_then(|r| r.get("weapon")).and_then(Value::as_str) != Some("melee"),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_like_javascript() {
        assert_eq!(r2(1.005), 1.0); // 100.49999... in floating point, as in JavaScript
        assert_eq!(r2(-2.345), -2.35); // -234.50000000000003
        assert_eq!(r2(-0.125), -0.12); // halves go up (f64::round would give -0.13)
    }

    #[test]
    fn simplify_keeps_corners() {
        let line = [[0.0, 0.0], [1.0, 0.01], [2.0, 0.0], [2.0, 5.0]];
        assert_eq!(simplify(&line, 0.5), vec![[0.0, 0.0], [2.0, 0.0], [2.0, 5.0]]);
    }

    #[test]
    fn plan_of_an_open_floor_drill() {
        let doc = json!({
            "rules": { "duration": 60, "weapon": "vandal" },
            "actors": [{ "id": "a", "body": { "shape": "humanoid" } }],
            "spawners": [{ "id": "s", "actorTemplateId": "a", "position": { "x": 1, "z": 2 } }],
            "playerSpawn": { "position": { "x": 0, "z": 0 } },
        });
        let out = plan(&json!({ "doc": doc }), Path::new("missing")).unwrap();
        assert_eq!(out["bots"], json!([[[1, 2]]]));
        assert_eq!(out["starts"], json!([[0, 0, 0]]));
        assert_eq!(out["count"], json!(1));
        assert_eq!(out["seconds"], json!(60));
        assert_eq!(out["buy"], json!(true));
        assert_eq!(out["floor"], json!([[-4, -4], [5, -4], [5, 6], [-4, 6]]));
    }
}
