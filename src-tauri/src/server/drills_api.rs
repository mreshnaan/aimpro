//! Drill endpoints: the lobby's training list, scenes (with shuffle, enemy rank, Aim Rush room and
//! Match lobby tweaks applied), enemy-rank picks and drill renames. Ports of the matching routes in
//! upstream `main.js`.

use super::files::resolve_base;
use super::respond;
use super::Query;
use crate::game::{aim_rush_room, drill_shuffle, drill_tweaks, enemy_rank};
use crate::state::AppState;
use crate::studio::drills::Entry;
use crate::util::json::{clip, ok_envelope, read_value, str_field, truthy};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use serde_json::{json, Map, Value};
use std::collections::HashSet;

pub const WORKSHOP_LIST: &str = "/prod-api/api/v1/public/val/aimlab/workshop";
pub const SCENE_PREFIX: &str = "/prod-api/api/v1/public/val/aimlab/scenes/";

pub(super) fn is_code(code: &str) -> bool {
    (1..=64).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn is_share_code(code: &str) -> bool {
    code.len() == 16 && code.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Writes from the page carry `X-Aim-Local: 1`, so another web page cannot change a drill.
pub(super) fn is_local_write(headers: &HeaderMap) -> bool {
    headers.get("x-aim-local").is_some_and(|v| v == "1")
}

fn own<'a>(mine: &'a [Entry], code: &str) -> Option<&'a Entry> {
    mine.iter().find(|e| e.code() == code)
}

/// A scene the game ships as a file (`base/.../scenes/<code>`), unwrapped from its envelope.
fn shipped_scene(state: &AppState, code: &str) -> Option<Value> {
    let value = read_value(&resolve_base(state, &format!("{SCENE_PREFIX}{code}"))?)?;
    Some(if truthy(value.get("data")) { value["data"].clone() } else { value })
}

pub(super) fn local_scene(state: &AppState, mine: &[Entry], code: &str) -> Option<Value> {
    own(mine, code).map(|e| e.scene.clone())
        .or_else(|| state.catalog.scenes.get(code).cloned())
        .or_else(|| is_code(code).then(|| shipped_scene(state, code)).flatten())
}

/// The training list: own drills first, then the site's list, then bundled drills; no duplicates.
pub fn training_list(state: &AppState) -> Option<Response> {
    let mut list = read_value(&resolve_base(state, WORKSHOP_LIST)?)?;
    let hidden: HashSet<String> = state.catalog.hidden_codes().into_iter().collect();
    let mine = state.studio.own_entries();
    let own_items = mine.iter().map(|e| e.item.clone())
        .filter(|item| { let c = str_field(item, "shareCode"); !(state.catalog.is_exported(c) || hidden.contains(c)) });
    let site_items = list.get("data").and_then(Value::as_array).cloned().unwrap_or_default();
    let bundled = state.catalog.items.iter().map(|i| state.catalog.named_item(i));
    let mut seen = HashSet::new();
    let merged: Vec<Value> = own_items.chain(site_items).chain(bundled)
        .filter(|item| { let c = str_field(item, "shareCode"); !c.is_empty() && seen.insert(c.to_string()) })
        .collect();
    list["data"] = Value::Array(merged);
    Some(respond::json(&list))
}

/// A scene for the game to load, with the drill's shuffle, the picked enemy rank and its tweaks applied.
pub fn scene(state: &AppState, code: &str) -> Option<Response> {
    let mine = state.studio.own_entries();
    let catalog = &state.catalog;
    let picked = catalog.enemy_ranks.get(code);
    let tweaks = catalog.drill_tweaks.get_value(code);
    let bundled = || {
        let scene = catalog.bundled_scene(code)?;
        Some(if aim_rush_room::is_card(code) { aim_rush_room::apply(scene, catalog.aim_rush_room.get_value(code).as_ref()) } else { scene })
    };
    let found = own(&mine, code).map(|e| (e.scene.clone(), true)).or_else(|| bundled().map(|s| (s, false)));
    if let Some((scene, is_own)) = found {
        let shuffled = drill_shuffle::shuffle_scene(scene, Some(code));
        let ranked = enemy_rank::scene_with_rank(shuffled, picked.as_deref(), is_own);
        return Some(respond::json(&ok_envelope(drill_tweaks::apply(ranked, tweaks.as_ref()))));
    }
    // A scene the game ships: the rank's rules apply to it too, picked or not.
    let mut file = read_value(&resolve_base(state, &format!("{SCENE_PREFIX}{code}"))?)?;
    if truthy(file.get("data")) {
        let ranked = enemy_rank::scene_with_rank(file["data"].take(), picked.as_deref(), false);
        file["data"] = drill_tweaks::apply(ranked, tweaks.as_ref());
        return Some(respond::json(&file));
    }
    None
}

/// `?codes=a,b` asks which cards can have an enemy rank; `?code=..&set=<rank>` saves a pick.
pub fn enemy_rank(state: &AppState, query: &Query, headers: &HeaderMap) -> Response {
    let mine = state.studio.own_entries();
    let code = query.get("code").unwrap_or_default();
    if let Some(set) = query.get("set") {
        if !is_local_write(headers) || !enemy_rank::is_rank(Some(&set)) || !is_code(&code) {
            return respond::status_only(StatusCode::BAD_REQUEST);
        }
        let scene = local_scene(state, &mine, &code);
        let made = scene.as_ref().and_then(|s| enemy_rank::info(s, None)["made"].as_str().map(str::to_string));
        let keep = if made.as_deref() == Some(set.as_str()) { None } else { Some(set.as_str()) };
        if let Err(error) = state.catalog.enemy_ranks.set(&code, keep) {
            log::warn!("enemy rank: {error}");
        }
        let card = match &scene {
            Some(s) => enemy_rank::info(s, state.catalog.enemy_ranks.get(&code).as_deref()),
            None => json!({ "eligible": true, "rank": set }),
        };
        return respond::json(&json!({ code: card }));
    }
    let mut cards = Map::new();
    for c in query.get("codes").unwrap_or_default().split(',').take(200).filter(|c| is_code(c)) {
        let scene = local_scene(state, &mine, c);
        let Some(scene) = scene else { cards.insert(c.into(), json!({ "eligible": false })); continue };
        let mut card = enemy_rank::info(&scene, state.catalog.enemy_ranks.get(c).as_deref());
        let bundled = state.catalog.scenes.contains_key(c);
        if bundled && truthy(scene.get("aimShuffle")) { card["isNew"] = json!(true); }
        if bundled { card["renamable"] = json!(true); }
        if card["eligible"] == json!(true) {
            card["healFrom"] = Value::Null; // the rank no longer refills HP (upstream rank-refill-removed-v1)
        }
        cards.insert(c.into(), card);
    }
    respond::json(&json!({ "canRename": true, "ranks": enemy_rank::rank_list(), "cards": cards }))
}

/// Renames a bundled drill for this player (`drill-names.json`); the drill file is not touched.
pub fn rename(state: &AppState, query: &Query, headers: &HeaderMap) -> Response {
    let code = query.get("code").unwrap_or_default();
    let name = clip(query.get("name").unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ").as_str(), 60);
    if !is_local_write(headers) || !is_share_code(&code) || name.is_empty() {
        return respond::status_only(StatusCode::BAD_REQUEST);
    }
    let catalog = &state.catalog;
    let Some(item) = catalog.item(&code) else {
        return respond::json(&json!({ "error": "This drill can't be renamed here." }));
    };
    let taken = catalog.items.iter()
        .any(|i| str_field(i, "shareCode") != code && catalog.display_name(i).to_lowercase() == name.to_lowercase());
    if taken {
        return respond::json(&json!({ "error": "Another drill already has that name." }));
    }
    let keep = (name != str_field(item, "name")).then_some(name.as_str());
    match catalog.drill_names.set(&code, keep) {
        Ok(()) => respond::json(&json!({ "name": name })),
        Err(error) => respond::json(&json!({ "error": format!("Could not save: {error}") })),
    }
}
