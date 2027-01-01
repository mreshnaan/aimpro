//! Tests for `aim_rush_room.rs`, kept out of the source file (docs/CODE_STANDARDS.md).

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
