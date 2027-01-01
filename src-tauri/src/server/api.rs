//! Local answers for the site's online API. Accounts, leaderboards, polls and the Community
//! Workshop are not part of this build, so they answer "empty" in the shapes the page expects.

use super::{drills_api, files, lobby_api, respond, Query};
use crate::state::AppState;
use crate::util::json::ok_envelope;
use crate::util::time::iso_now;
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::Response;
use serde_json::json;

const COMMUNITY_ITEMS: &str = "/prod-api/api/v1/public/val/aimlab/pw/items";
const COMMUNITY_LOOKUP: &str = "/prod-api/api/v1/val/aimlab/pw/items/lookup";
const COVERS: &str = "/prod-api/api/v1/public/val/aimlab/pw/covers/";
const LANG_PACK: &str = "/_aim_lang/";
/// Account and lag-report parts of the site, served empty.
const REMOVED_SCRIPTS: [&str; 4] = [
    "/_assets/r20261021-1/js/account.js",
    "/_assets/r20261021-1/js/performance-access.js",
    "/_assets/r20261021-1/js/performance-diagnostics-ui.mjs",
    "/_assets/r20261021-1/js/diagnostic-delivery.mjs",
];
const REMOVED_STYLES: [&str; 1] = ["/_assets/r20261021-1/css/account.css"];

/// Whether a POST is one this server answers (everything else online-only gets 404).
pub fn accepts_post(requested: &str) -> bool {
    requested == COMMUNITY_LOOKUP
}

/// `<16 hex>-<version>[-s].jpg`: a cover uploaded to the online workshop.
fn is_workshop_cover(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".jpg") else { return false };
    let stem = stem.strip_suffix("-s").unwrap_or(stem);
    let Some((code, version)) = stem.split_once('-') else { return false };
    code.len() == 16 && code.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        && (1..=16).contains(&version.len()) && version.bytes().all(|b| b.is_ascii_digit())
}

/// The Community Workshop catalog with no drills, in each shape the lobby asks for.
fn empty_community(requested: &str) -> Response {
    let rest = &requested[COMMUNITY_ITEMS.len()..];
    let data = match rest {
        "/home" => json!({ "stage": [], "fresh": [], "freshTotal": 0, "hot": [], "quality": [], "local": true, "capturedAt": iso_now() }),
        "" => json!({ "list": [], "total": 0, "countAll": 0, "countMap": 0, "countBall": 0, "countByMap": {},
            "localCoverage": { "sourceTotal": 0, "captured": 0, "complete": true } }),
        _ if rest.starts_with("/batch/") => json!([]),
        _ => json!(null),
    };
    respond::json(&ok_envelope(data))
}

/// Answers the request if it is one of the local API routes.
pub async fn route(state: &AppState, method: &Method, requested: &str, query: &Query, headers: &HeaderMap) -> Option<Response> {
    if method == Method::POST {
        return Some(respond::json(&ok_envelope(json!([]))));
    }
    let response = match requested {
        "/prod-api/api/v1/public/val/aimlab/pw/covers/default-arena.jpg"
        | "/prod-api/api/v1/public/val/aimlab/pw/covers/default-arena-s.jpg" => respond::redirect("/local/training-range-thumb.png"),
        "/prod-api/api/v1/public/val/aimlab/polls" => respond::json(&ok_envelope(json!({ "running": [], "ended": [] }))),
        "/api/local/account" => respond::json(&json!({ "success": true, "user": null, "scoreSync": null })),
        "/aim/studio" | "/studio" => respond::redirect(files::STUDIO_PATH),
        "/api/local/drill-rename" => drills_api::rename(state, query, headers),
        "/api/local/enemy-rank" => drills_api::enemy_rank(state, query, headers),
        "/api/local/drill-tweaks" => lobby_api::drill_tweaks(state, query, headers),
        "/api/local/aim-rush-room" => lobby_api::aim_rush_room(state, query, headers),
        "/api/local/drill-plan" => lobby_api::drill_plan(state, query),
        drills_api::WORKSHOP_LIST => return drills_api::training_list(state),
        _ if REMOVED_SCRIPTS.contains(&requested) => respond::empty("text/javascript"),
        _ if REMOVED_STYLES.contains(&requested) => respond::empty("text/css"),
        _ if requested.starts_with("/api/local/ranking") => respond::json(&json!({
            "success": true, "mapId": query.get("mapId").unwrap_or_default(),
            "mode": query.get("mode").unwrap_or_else(|| "desc".into()), "window": "ALL", "since": 0, "ranking": [],
        })),
        _ if requested.starts_with("/aim/studio/") => respond::redirect(files::STUDIO_PATH),
        _ if requested.starts_with(files::STUDIO_PATH) => files::studio(state, requested).await,
        _ if requested.starts_with("/api/local/workshop/") => respond::status_only(StatusCode::NOT_FOUND),
        _ if requested.strip_prefix(COVERS).is_some_and(is_workshop_cover) => respond::status_only(StatusCode::NOT_FOUND),
        _ if requested == COMMUNITY_ITEMS || requested.starts_with(&format!("{COMMUNITY_ITEMS}/")) => empty_community(requested),
        _ if requested.starts_with(drills_api::SCENE_PREFIX) => {
            return drills_api::scene(state, &requested[drills_api::SCENE_PREFIX.len()..]);
        }
        _ if requested.starts_with(LANG_PACK) => files::language_pack(state, &requested[LANG_PACK.len()..]).await,
        _ => return None,
    };
    Some(response)
}
