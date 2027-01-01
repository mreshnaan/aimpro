//! Tests for `drill_plan.rs`, kept out of the source file (docs/CODE_STANDARDS.md).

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
