//! The local game server on 127.0.0.1:<port>. The game is a website, so it is served the way the
//! Electron shell served it: local files plus a few local API answers, never anything online.

pub mod api;
pub mod drills_api;
pub mod files;
pub mod lobby_api;
pub mod respond;

use crate::state::SharedState;
use axum::extract::State;
use axum::http::{header, HeaderMap, Method, StatusCode, Uri};
use axum::response::Response;
use axum::Router;
use std::collections::HashMap;

/// Query-string parameters (last value wins).
pub struct Query(HashMap<String, String>);

impl Query {
    fn parse(uri: &Uri) -> Self {
        let pairs = form_urlencoded::parse(uri.query().unwrap_or("").as_bytes()).into_owned();
        Self(pairs.collect())
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
}

/// Only this machine's own addresses. A web page that points another host name at 127.0.0.1
/// (DNS rebinding) could otherwise read the player's drills through this server.
fn is_own_host(headers: &HeaderMap, port: u16) -> bool {
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("").to_ascii_lowercase();
    host == format!("localhost:{port}") || host == format!("127.0.0.1:{port}")
}

async fn handle(State(state): State<SharedState>, method: Method, uri: Uri, headers: HeaderMap) -> Response {
    let requested = files::decode(uri.path());
    let readable = method == Method::GET || method == Method::HEAD;
    if !readable && !(method == Method::POST && api::accepts_post(&requested)) {
        return respond::status_only(StatusCode::NOT_FOUND);
    }
    if !is_own_host(&headers, state.port) {
        return respond::status_only(StatusCode::FORBIDDEN);
    }
    let query = Query::parse(&uri);
    let response = match api::route(&state, &method, &requested, &query, &headers).await {
        Some(response) => response,
        None => files::serve(&state, &requested).await,
    };
    respond::revalidate(response, headers.get(header::IF_NONE_MATCH))
}

/// Binds the port (failing fast if it is taken) and serves in the background.
pub async fn start(state: SharedState) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", state.port)).await?;
    let app = Router::new().fallback(handle).with_state(state);
    tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, app).await {
            log::error!("game server stopped: {error}");
        }
    });
    Ok(())
}
