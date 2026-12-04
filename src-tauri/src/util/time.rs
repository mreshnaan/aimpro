//! Time and id helpers in the formats upstream stores on disk.

use chrono::Local;

/// `YYYY-MM-DD HH:MM:SS` in local time (studio drills, runs and bots).
pub fn now_stamp() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// `YYYY-MM-DD_HH-MM-SS` in local time (backup folder names).
pub fn file_stamp() -> String {
    Local::now().format("%Y-%m-%d_%H-%M-%S").to_string()
}

/// Milliseconds since the Unix epoch.
pub fn epoch_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// ISO-8601 UTC time with milliseconds.
pub fn iso_now() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

/// `crypto.randomBytes(8).toString("hex")`.
pub fn random_hex16() -> String {
    hex::encode(rand::random::<[u8; 8]>())
}
