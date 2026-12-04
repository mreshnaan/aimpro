//! Response builders shared by every route. All answers are `no-cache` (files change with updates).

use axum::body::Body;
use axum::http::{header, HeaderName, HeaderValue, StatusCode};
use axum::response::Response;
use serde_json::Value;

/// Page policy: only this server, inline code and data/blob URLs, plus Tauri's IPC endpoint.
/// It keeps the site's live ad loader and any other outside request from running, as the
/// Electron shell's request filter did.
const PAGE_CSP: &str = "default-src 'self' 'unsafe-inline' 'unsafe-eval' data: blob: ipc: http://ipc.localhost; \
    frame-src 'self' data: blob:; object-src 'none'; base-uri 'self'";

pub fn build(status: StatusCode, mime: Option<&str>, body: Body) -> Response {
    let mut builder = Response::builder().status(status).header(header::CACHE_CONTROL, "no-cache");
    if let Some(mime) = mime {
        builder = builder.header(header::CONTENT_TYPE, mime);
        if mime.starts_with("text/html") {
            builder = builder.header(header::CONTENT_SECURITY_POLICY, PAGE_CSP);
        }
    }
    builder.body(body).unwrap_or_else(|_| status_only(StatusCode::INTERNAL_SERVER_ERROR))
}

pub fn status_only(status: StatusCode) -> Response {
    let mut response = Response::new(Body::empty());
    *response.status_mut() = status;
    response
}

pub fn bytes(mime: &str, body: impl Into<Body>) -> Response {
    build(StatusCode::OK, Some(mime), body.into())
}

pub fn json(value: &Value) -> Response {
    bytes("application/json", value.to_string())
}

pub fn empty(mime: &str) -> Response {
    bytes(mime, Body::empty())
}

pub fn redirect(location: &str) -> Response {
    let mut response = status_only(StatusCode::FOUND);
    if let Ok(value) = HeaderValue::from_str(location) {
        response.headers_mut().insert(header::LOCATION, value);
    }
    response
}

pub fn not_found() -> Response {
    build(StatusCode::NOT_FOUND, Some("text/html"), Body::from("<h1>404 Not Found</h1>"))
}

/// Adds the extra headers `site_meta.json` lists for a URL.
pub fn with_headers(mut response: Response, extra: &[(String, String)]) -> Response {
    for (name, value) in extra {
        if let (Ok(name), Ok(value)) = (HeaderName::try_from(name.as_str()), HeaderValue::from_str(value)) {
            response.headers_mut().insert(name, value);
        }
    }
    response
}
