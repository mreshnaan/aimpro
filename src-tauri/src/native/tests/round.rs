//! Tests for `round.rs`, kept out of the source file (docs/CODE_STANDARDS.md).

use super::*;

#[test]
fn settings_drop_big_values_and_apply_locks() {
    let storage = json!({ "a": "1", "big": "x".repeat(BIG_VALUE + 1), "n": 5, "aim-native-agent": "smonk" });
    assert_eq!(settings_of(&storage, None), json!({ "a": "1", "aim-native-agent": "smonk", "aim-agent": "smonk" }));
    assert_eq!(settings_of(&json!({ "aim-agent": "jett" }), Some("raze")), json!({ "aim-agent": "raze" }));
}

#[test]
fn load_builds_a_clean_item() {
    let doc = json!({
        "meta": { "name": "" }, "environment": { "map": "ascent" }, "rules": { "lockAgent": "iso" }, "blocks": [1, 2],
        "actors": [{ "behaviors": [{ "kind": "replay", "live": 1 }, { "kind": "walk" }] }],
    });
    let known = json!({ "name": "Known", "description": null, "sort": "x", "featured": 1, "parSeconds": "9", "sceneKey": "" });
    let shuffle = json!({ "agentCount": 12, "groups": [{ "actors": ["a"], "keepLook": 1 }, { "actors": 3 }] });
    let brief = json!({ "shareCode": "abc", "type": "tracking", "easyAids": true });
    let m = load_message(doc, &brief, &json!({ "aim-agent": "jett" }), Some(&known), Some(&shuffle), "2027-01-01 00:00:00");
    let item = &m["drill"]["item"];
    assert_eq!(item["name"], "Known");
    assert_eq!(item["type"], "aim");
    assert_eq!(item["description"], "");
    assert_eq!(item["sort"], 0);
    assert_eq!(item["featured"], false);
    assert_eq!(item["sceneKey"], "abc");
    assert_eq!(item["mapId"], "ascent");
    assert_eq!(item["createTime"], "2027-01-01 00:00:00");
    assert!(item.get("parSeconds").is_none());
    let scene = &m["drill"]["scene"];
    assert_eq!(scene["blockCount"], 2);
    assert_eq!(scene["doc"]["aimShuffle"], json!({ "agentCount": 8, "groups": [{ "actors": ["a"], "keepLook": true, "keepWeapon": true }] }));
    assert_eq!(scene["doc"]["actors"][0]["behaviors"][0], json!({ "kind": "replay", "live": 1, "hz": 30, "playback": "once", "fireWhen": "sees", "hold": "move", "frames": [] }));
    assert_eq!(m["storage"], json!({ "aim-agent": "iso" }));
    assert_eq!(m["easyAids"], true);
}

#[test]
fn unknown_maps_and_hosts() {
    let m = load_message(json!({ "environment": { "map": "moon" } }), &json!({}), &json!({}), None, None, "t");
    assert!(m["drill"]["item"].get("mapId").is_none());
    assert_eq!(m["drill"]["item"]["sceneKey"], "host");
    assert_eq!(m["drill"]["item"]["name"], "Drill");
}

#[test]
fn commands_and_skins() {
    assert_eq!(command_message("start", None, None), Some(json!({ "type": "start" })));
    assert_eq!(command_message("resume", Some(&json!({ "k": "v" })), None), Some(json!({ "type": "resume", "storage": { "k": "v" } })));
    assert_eq!(command_message("replay", None, None), None);
    assert_eq!(command_message("shutdown", None, None), None);
    assert_eq!(command_message("watch-control", Some(&json!({ "seek": 5, "speed": "x", "paused": true, "evil": 1 })), None),
        Some(json!({ "type": "watch-control", "seek": 5.0, "paused": true })));
    assert_eq!(clean_skin("vandal", &json!({ "es-vandal-skin": "prelude-vandal", "es-prelude-chroma": "blue" })),
        Some(json!({ "es-vandal-skin": "prelude-vandal", "es-prelude-chroma": "blue" })));
    assert_eq!(clean_skin("vandal", &json!({ "es-vandal-skin": "x", "other": "1" })), None);
    assert_eq!(clean_skin("vandal", &json!({ "es-vandal-skin": "../x" })), None);
    assert_eq!(clean_skin("rocket", &json!({ "es-rocket-skin": "x" })), None);
}
