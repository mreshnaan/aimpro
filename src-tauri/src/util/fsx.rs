//! Small filesystem helpers reused by the stores, backups and migration.

use std::fs;
use std::io;
use std::path::Path;

/// Recursively copies `from` into `to` (created if needed). Chromium's LOCK files are skipped.
pub fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else if entry.file_name() != "LOCK" {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// `<file>.tmp`: where a file is written before it replaces the real one.
pub fn tmp_path(path: &Path) -> std::path::PathBuf {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    tmp.into()
}

/// Writes a file through `<file>.tmp` and a rename, so a crash never leaves half a file.
pub fn write_bytes_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = tmp_path(path);
    fs::write(&tmp, data)?;
    replace_file(&tmp, path)
}

/// Moves a finished `tmp` over `path`. Antivirus scanners briefly lock a fresh file, so a refused rename
/// is retried for about 10 s.
pub fn replace_file(tmp: &Path, path: &Path) -> io::Result<()> {
    let mut attempt = 0u64;
    loop {
        attempt += 1;
        match fs::rename(tmp, path) {
            Err(error) if attempt < 12 && error.kind() == io::ErrorKind::PermissionDenied => {
                std::thread::sleep(std::time::Duration::from_millis((150 * attempt).min(2000)));
            }
            result => return result,
        }
    }
}

/// Copies a file or a folder.
pub fn copy_any(from: &Path, to: &Path) -> io::Result<()> {
    if from.is_dir() {
        copy_dir(from, to)
    } else {
        if let Some(dir) = to.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::copy(from, to).map(|_| ())
    }
}

/// Total size in bytes of every file under `dir`.
pub fn dir_size(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else { return 0 };
    entries
        .flatten()
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => dir_size(&entry.path()),
            _ => entry.metadata().map_or(0, |m| m.len()),
        })
        .sum()
}

/// Paths of the `*.json` files directly inside `dir` (empty when the folder is missing).
pub fn json_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect()
}

/// Removes a file or folder if present.
pub fn remove_any(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path)
    } else if path.exists() {
        fs::remove_file(path)
    } else {
        Ok(())
    }
}

/// Keeps only hexadecimal characters, so an id from the page can never leave its folder.
pub fn hex_only(id: &str) -> String {
    id.chars().filter(char::is_ascii_hexdigit).collect()
}
