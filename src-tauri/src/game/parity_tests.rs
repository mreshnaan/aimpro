//! Checks the Rust drill logic against upstream's JavaScript on every bundled drill.
//! Fixtures come from `npm run parity` (gen/parity.json); the tests skip when it is missing.

use super::{drill_shuffle, enemy_rank, scene};
use serde_json::Value;
use std::path::PathBuf;

fn cases() -> Vec<Value> {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("gen").join("parity.json");
    let Some(fixtures) = crate::util::json::read_value(&file) else {
        eprintln!("skipped: run `npm run parity` to create {}", file.display());
        return Vec::new();
    };
    fixtures["cases"].as_array().cloned().unwrap_or_default()
}

/// Scenes must match exactly, including the serialised document and its byte count.
fn same_scene(actual: &Value, expected: &Value) -> bool {
    actual == expected
}

#[test]
fn enemy_rank_matches_upstream() {
    for case in cases() {
        let code = case["code"].as_str().unwrap();
        let drill = &case["scene"];
        let kind = case["type"].as_str();
        assert_eq!(enemy_rank::info(drill, None), case["info"], "info {code}");
        assert_eq!(enemy_rank::is_hold_site(drill, kind), case["hold"].as_bool().unwrap(), "hold {code}");
        assert_eq!(enemy_rank::heal_from(drill, kind), case["healFrom"], "healFrom {code}");
        for (id, expected) in case["ranks"].as_object().unwrap() {
            assert_eq!(enemy_rank::info(drill, Some(id)), expected["info"], "info {code} {id}");
            let hold = case["hold"].as_bool();
            let actual = enemy_rank::scene_with_rank(drill.clone(), Some(id), hold, false);
            assert!(same_scene(&actual, &expected["scene"]), "sceneWithRank {code} {id}");
        }
    }
}

#[test]
fn seeded_shuffle_matches_upstream() {
    for case in cases() {
        let code = case["code"].as_str().unwrap();
        let actual = drill_shuffle::shuffle_scene(case["scene"].clone(), Some(code));
        let expected = &case["shuffled"];
        // Agents and rifles are seeded by the drill code and must match exactly; who crouches is
        // random per round, so motion is left out of the comparison.
        let without_motion = |s: &Value| {
            let mut doc = scene::parse_doc(s).unwrap_or_default();
            for actor in doc["actors"].as_array_mut().into_iter().flatten() {
                if let Some(body) = actor.get_mut("body").and_then(Value::as_object_mut) { body.remove("motion"); }
            }
            doc
        };
        assert_eq!(without_motion(&actual), without_motion(expected), "shuffle {code}");
        assert_eq!(actual.get("aimShuffle"), None, "aimShuffle removed {code}");
    }
}
