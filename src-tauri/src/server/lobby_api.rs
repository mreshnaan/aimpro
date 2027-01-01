//! Endpoints behind the Match lobby (upstream 1.5+ `main.js`): per-drill tweaks, the Aim Rush room and the
//! drill's top-down plan. Reads are open; writes need the `X-Aim-Local` header (see `drills_api`).

use super::drills_api::{is_code, is_local_write, local_scene};
use super::{respond, Query};
use crate::game::{aim_rush_room, drill_plan, drill_tweaks};
use crate::state::AppState;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use serde_json::{json, Value};

/// A `set=<json>` write, refused without the local header or with invalid JSON.
fn parse_write(query: &Query, headers: &HeaderMap) -> Result<Option<Value>, Response> {
    let Some(set) = query.get("set") else { return Ok(None) };
    if !is_local_write(headers) {
        return Err(respond::status_only(StatusCode::BAD_REQUEST));
    }
    serde_json::from_str(&set).map(Some).map_err(|_| respond::status_only(StatusCode::BAD_REQUEST))
}

/// `?code=<drill>` reads its round length / headshots / tracking picks; `&set=<json>` saves them.
pub fn drill_tweaks(state: &AppState, query: &Query, headers: &HeaderMap) -> Response {
    let code = query.get("code").unwrap_or_default();
    if !drill_tweaks::ok_code(&code) {
        return respond::status_only(StatusCode::BAD_REQUEST);
    }
    let store = &state.catalog.drill_tweaks;
    match parse_write(query, headers) {
        Err(refused) => return refused,
        Ok(Some(picks)) => {
            let picks = drill_tweaks::clean(Some(&picks));
            let keep = (!picks.is_empty()).then(|| Value::Object(picks));
            if let Err(error) = store.set_value(&code, keep) {
                log::warn!("drill tweaks: {error}");
            }
        }
        Ok(None) => {}
    }
    respond::json(&json!({
        "tweaks": drill_tweaks::clean(store.get_value(&code).as_ref()),
        "lengths": drill_tweaks::LENGTHS,
        "tracking": drill_tweaks::is_tracking(state.catalog.scenes.get(&code)),
    }))
}

/// `?code=<card>` reads the Aim Rush bot count and Mirror; `&set=<json>` saves them.
pub fn aim_rush_room(state: &AppState, query: &Query, headers: &HeaderMap) -> Response {
    let code = query.get("code").unwrap_or_default();
    if !aim_rush_room::is_card(&code) {
        return respond::status_only(StatusCode::NOT_FOUND);
    }
    let store = &state.catalog.aim_rush_room;
    match parse_write(query, headers) {
        Err(refused) => return refused,
        Ok(Some(picks)) => {
            if let Err(error) = store.set_value(&code, Some(aim_rush_room::clean(Some(&picks)))) {
                log::warn!("aim rush room: {error}");
            }
        }
        Ok(None) => {}
    }
    respond::json(&json!({ "picks": aim_rush_room::clean(store.get_value(&code).as_ref()), "max": aim_rush_room::MAX }))
}

/// `?code=<drill>`: bot spots, starts and walls for the lobby's flat map.
pub fn drill_plan(state: &AppState, query: &Query) -> Response {
    let code = query.get("code").unwrap_or_default();
    let mine = state.studio.own_entries();
    let Some(scene) = is_code(&code).then(|| local_scene(state, &mine, &code)).flatten() else {
        return respond::status_only(StatusCode::NOT_FOUND);
    };
    respond::json(&drill_plan::plan(&scene, &state.paths.studio).unwrap_or_else(|| json!({ "error": "No plan." })))
}
