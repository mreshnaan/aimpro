//! Static files. Layers, top first: `gen/overlay` (patched bundles), `resources/web/site` (upstream's
//! rebuilt game), `resources/web/base` (the original site). Game pages get the theme, UI scripts and the
//! language loader built in. Large assets are streamed from disk instead of read into memory.

use super::respond;
use crate::state::AppState;
use axum::body::Body;
use axum::response::Response;
use percent_encoding::percent_decode_str;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use tokio_util::io::ReaderStream;

const SELF_NAME: &str = "__self__";
const START_PATH: &str = "/aim";
pub const STUDIO_PATH: &str = "/studio/";

/// A URL's MIME type (if listed) and extra response headers.
type MetaEntry = (Option<String>, Vec<(String, String)>);

/// Per-URL MIME type and headers from `site_meta.json`.
#[derive(Default)]
pub struct SiteMeta(HashMap<String, MetaEntry>);

impl SiteMeta {
    pub fn load(path: &Path) -> Self {
        let raw = crate::util::json::read_value(path).and_then(|v| v.as_object().cloned()).unwrap_or_default();
        Self(raw.into_iter().map(|(url, entry)| {
            let mime = entry.get("mime").and_then(Value::as_str).map(str::to_string);
            let headers = entry.get("headers").and_then(Value::as_object).map(|h| {
                h.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect()
            }).unwrap_or_default();
            (url, (mime, headers))
        }).collect())
    }
}

/// HTML fragments built by `npm run prepare-game` (gen/inject).
#[derive(Default)]
pub struct Injections {
    pub head: String,
    pub body: String,
    pub studio_body: String,
    pub lang_head: String,
}

impl Injections {
    pub fn load(dir: &Path) -> Self {
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_else(|error| {
            log::error!("missing {name} ({error}); run `npm run prepare-game`");
            String::new()
        });
        Self { head: read("head.html"), body: read("body.html"), studio_body: read("studio-body.html"), lang_head: read("lang-head.html") }
    }
}

/// `decodeURIComponent`, keeping the input when it is not valid UTF-8.
pub fn decode(text: &str) -> String {
    percent_decode_str(text).decode_utf8().map_or_else(|_| text.to_string(), std::borrow::Cow::into_owned)
}

/// A path inside `root` for a URL path, or `None`. Splits on both separators and drops `..`,
/// `.` and drive-like parts, so no request can reach a file outside the folder.
pub fn safe_join(root: &Path, url_path: &str, fallback: Option<&str>) -> Option<PathBuf> {
    if url_path.contains('\0') {
        return None;
    }
    let mut parts: Vec<&str> = url_path.split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != "." && *p != ".." && !p.contains(':'))
        .collect();
    let trailing = url_path.ends_with('/') || url_path.ends_with('\\');
    match fallback {
        Some(name) if trailing || parts.is_empty() => parts.push(name),
        None if parts.is_empty() => return None,
        _ => {}
    }
    let full = parts.iter().fold(root.to_path_buf(), |acc, part| acc.join(part));
    full.components().all(|c| !matches!(c, Component::ParentDir)).then_some(full)
}

pub fn mime_for(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "js" | "mjs" => "text/javascript", "wasm" => "application/wasm", "ktx2" => "image/ktx2",
        "glb" => "model/gltf-binary", "gltf" => "model/gltf+json", "webmanifest" => "application/manifest+json",
        "html" | "htm" => "text/html", "css" => "text/css", "json" => "application/json", "txt" => "text/plain",
        "xml" => "text/xml", "png" => "image/png", "jpg" | "jpeg" => "image/jpeg", "gif" => "image/gif",
        "webp" => "image/webp", "avif" => "image/avif", "svg" => "image/svg+xml", "ico" => "image/vnd.microsoft.icon",
        "ogg" => "audio/ogg", "mp3" => "audio/mpeg", "wav" => "audio/x-wav", "mp4" => "video/mp4", "webm" => "video/webm",
        "woff" => "font/woff", "woff2" => "font/woff2", "ttf" => "font/ttf", "otf" => "font/otf",
        "bin" => "application/octet-stream",
        _ => return None,
    })
}

/// Streams a file from disk.
/// Streams a file from disk, tagged with an ETag so a repeat load can be answered with 304.
async fn stream(path: &Path, mime: &str) -> Response {
    let Ok(file) = tokio::fs::File::open(path).await else { return respond::not_found() };
    let tag = file.metadata().await.ok().map(|meta| respond::etag_for(&meta));
    let response = respond::bytes(mime, Body::from_stream(ReaderStream::with_capacity(file, 256 * 1024)));
    match tag {
        Some(tag) => respond::with_etag(response, &tag),
        None => response,
    }
}

/// Inserts `fragment` before the first (or last) case-insensitive match of `marker`, else appends it.
fn insert_html(html: &str, fragment: &str, marker: &str, last: bool) -> String {
    let lower = html.to_ascii_lowercase();
    let found = if last { lower.rfind(marker) } else { lower.find(marker) };
    match found {
        Some(at) => format!("{}{fragment}{}", &html[..at], &html[at..]),
        None => format!("{html}{fragment}"),
    }
}

fn after_head_open(html: &str, fragment: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let open = lower.match_indices("<head").find(|(i, _)| matches!(lower.as_bytes().get(i + 5), Some(b'>' | b' ' | b'\t' | b'\n' | b'\r')));
    match open.and_then(|(i, _)| lower[i..].find('>').map(|end| i + end + 1)) {
        Some(at) => format!("{}{fragment}{}", &html[..at], &html[at..]),
        None => html.to_string(),
    }
}

/// A game page: language loader first, then theme CSS in `<head>`, and before `</body>` the custom skin
/// list (the Collection and its picker read `__aimFolderSkins`) and the UI scripts.
fn game_page(state: &AppState, html: &str) -> String {
    let html = after_head_open(html, &state.inject.lang_head);
    let html = insert_html(&html, &state.inject.head, "</head", false);
    let skins = state.skins.list().to_string().replace("</", "<\\/");
    let body = format!("<script>window.__aimFolderSkins = {skins};</script>{}", state.inject.body);
    insert_html(&html, &body, "</body", true)
}

/// The Creator's pages (`/studio/...`): language loader and the loading screen.
pub async fn studio(state: &AppState, requested: &str) -> Response {
    let Some(file) = safe_join(&state.paths.studio, &requested[STUDIO_PATH.len()..], Some("index.html")).filter(|f| f.is_file()) else {
        return respond::not_found();
    };
    let mime = mime_for(&file).unwrap_or("application/octet-stream");
    if mime != "text/html" {
        return stream(&file, mime).await;
    }
    match tokio::fs::read_to_string(&file).await {
        Ok(html) => {
            let html = after_head_open(&html, &state.inject.lang_head);
            respond::bytes(mime, insert_html(&html, &state.inject.studio_body, "</body", true))
        }
        Err(_) => respond::not_found(),
    }
}

/// A file from `base/` for a URL path: the file itself, or a folder's `__self__` / `index.html`.
pub fn resolve_base(state: &AppState, url_path: &str) -> Option<PathBuf> {
    let path = safe_join(&state.paths.base, url_path, Some("index.html"))?;
    if path.is_dir() {
        return [SELF_NAME, "index.html"].iter().map(|n| path.join(n)).find(|p| p.is_file());
    }
    path.is_file().then_some(path)
}

/// Every other GET: overlay, then site, then base (with `site_meta.json` types and headers).
pub async fn serve(state: &AppState, requested: &str) -> Response {
    // A custom skin's own picture, at the Collection's usual address for skin pictures.
    if let Some(picture) = requested.starts_with("/aim-ui/collection/").then(|| state.skins.thumbnail(requested)).flatten() {
        return stream(&picture, "image/png").await;
    }
    for layer in [&state.paths.overlay, &state.paths.site] {
        if let Some(file) = safe_join(layer, requested, None).filter(|f| f.is_file()) {
            return stream(&file, mime_for(&file).unwrap_or("application/octet-stream")).await;
        }
    }
    let Some(file) = resolve_base(state, requested) else {
        if requested == "/" || requested == "/index.html" {
            return respond::redirect(START_PATH);
        }
        log::debug!("missing: {requested}");
        return respond::not_found();
    };
    let (meta_mime, headers) = state.meta.0.get(requested).cloned().unwrap_or_default();
    let named = requested.rsplit('/').next().is_some_and(|n| n.contains('.'));
    let mime = meta_mime.or_else(|| mime_for(&file).map(str::to_string))
        .unwrap_or_else(|| if named { "application/octet-stream".into() } else { "text/html".into() });
    let is_game_page = mime.starts_with("text/html") && (requested == START_PATH || requested.starts_with("/aim/"));
    let response = if is_game_page {
        match tokio::fs::read_to_string(&file).await {
            Ok(html) => respond::bytes(&mime, game_page(state, &html)),
            Err(_) => respond::not_found(),
        }
    } else {
        stream(&file, &mime).await
    };
    respond::with_headers(response, &headers)
}

/// `/_aim_lang/<code>.js`: a language pack (English needs none).
pub async fn language_pack(state: &AppState, name: &str) -> Response {
    let code = name.trim_end_matches(".js");
    // Same list as scripts/lib/ui-sources.mjs LANG_CODES (English has no pack).
    if !["ko", "ja", "zh", "ru", "pt-BR"].contains(&code) {
        return respond::status_only(axum::http::StatusCode::NOT_FOUND);
    }
    stream(&state.paths.lang.join(format!("{code}.js")), "text/javascript").await
}
