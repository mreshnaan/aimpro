//! JSON helpers shared by the stores, catalog and server: atomic files and JavaScript-like reads.

use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::io;
use std::path::Path;

/// Reads and parses a JSON file; `None` when missing or invalid. A UTF-8 BOM is tolerated.
pub fn read_value(path: &Path) -> Option<Value> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// Writes JSON through a temporary file and a rename, so a crash never leaves half a file.
pub fn write_atomic(path: &Path, value: &impl Serialize) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    fs::write(&tmp, serde_json::to_vec(value).map_err(io::Error::other)?)?;
    fs::rename(&tmp, path)
}

/// JavaScript truthiness for a JSON value (`null`, `false`, `0`, `""` are falsy).
pub fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// `String(value)` from JavaScript, with `fallback` for falsy values (the `value || fallback` idiom).
pub fn js_string_or(value: Option<&Value>, fallback: &str) -> String {
    if !truthy(value) {
        return fallback.to_string();
    }
    match value {
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
        None => fallback.to_string(),
    }
}

/// A number as JavaScript writes it: whole values without a fraction (`9`, not `9.0`).
pub fn js_number(value: f64) -> Value {
    if value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
        Value::from(value as i64)
    } else {
        Value::from(value)
    }
}

/// `str.slice(0, max)` by characters.
pub fn clip(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// JavaScript `string.length` (UTF-16 code units), used where upstream stores `text.length`.
pub fn js_length(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The `{ code: "00000", data, msg: "", local: true }` envelope the site's API answers with.
pub fn ok_envelope(data: Value) -> Value {
    serde_json::json!({ "code": "00000", "data": data, "msg": "", "local": true })
}

/// A string field of an object, or `""`.
pub fn str_field<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}
