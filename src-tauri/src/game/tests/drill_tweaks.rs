//! Tests for `drill_tweaks.rs`, kept out of the source file (docs/CODE_STANDARDS.md).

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
