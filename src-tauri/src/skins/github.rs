//! The downloadable skins: one snapshot of the `CustomSkins` folder of upstream's GitHub repository (port of
//! upstream `app/skin-github.js`). No Git client, no credentials, no URLs from the page: the snapshot is pinned
//! to one commit and every file is checked against its Git blob id.

use super::files::{check, git_oid, header, safe_dir, safe_path, valid_id};
use serde_json::Value;
use std::time::Duration;

/// AimPro's copy of open-aim, whose `CustomSkins` folder is the Collection's download catalog.
const REPO: &str = "mreshnaan/open-aim-backup";
const BRANCH: &str = "main";
const MIB: usize = 1024 * 1024;

/// One skin folder on GitHub.
#[derive(Clone)]
pub struct Row {
    pub id: String,
    /// The folder's Git tree id: changes whenever any of its files does.
    pub tree: String,
    pub files: Vec<RemoteFile>,
    pub bytes: u64,
}

#[derive(Clone)]
pub struct RemoteFile {
    pub rel: String,
    pub oid: String,
    pub bytes: u64,
}

pub struct Snapshot {
    client: reqwest::Client,
    pub commit: String,
    pub rows: Vec<Row>,
}

fn oid_ok(s: Option<&str>) -> bool {
    s.is_some_and(|s| s.len() == 40 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent("AimPro-skin-sync")
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap_or_default()
}

/// At most `limit` bytes from `url` (a 200 answer only).
async fn fetch(client: &reqwest::Client, url: &str, limit: usize, timeout: Duration) -> Result<Vec<u8>, String> {
    let work = async {
        let mut response = client.get(url).send().await.map_err(|e| e.to_string())?;
        check(response.status().as_u16() == 200, format!("Unexpected skin response (HTTP {})", response.status()))?;
        let mut out = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
            check(out.len() + chunk.len() <= limit, "Download exceeds declared size")?;
            out.extend_from_slice(&chunk);
        }
        Ok(out)
    };
    tokio::time::timeout(timeout, work).await.map_err(|_| "The skin download timed out".to_string())?
}

/// The skin folders of a `git/trees/<commit>:CustomSkins?recursive=1` answer. A broken folder is skipped
/// (its reason goes to `reject`), a broken answer fails.
pub fn parse_tree(doc: &Value, reject: &mut (dyn FnMut(String) + Send)) -> Result<Vec<Row>, String> {
    let tree = doc.get("tree").and_then(Value::as_array);
    check(doc.get("truncated") == Some(&Value::Bool(false)) && tree.is_some() && oid_ok(doc.get("sha").and_then(Value::as_str)),
        "Incomplete GitHub skin tree")?;
    let tree = tree.map(Vec::as_slice).unwrap_or_default();
    let mut rows: Vec<Row> = Vec::new();
    for entry in tree {
        let name = entry.get("path").and_then(Value::as_str);
        check(name.is_some() && oid_ok(entry.get("sha").and_then(Value::as_str)), "Invalid tree entry")?;
        let (name, kind) = (name.unwrap_or(""), entry.get("type").and_then(Value::as_str));
        if name.contains('/') || kind == Some("blob") {
            continue;
        }
        check(valid_id(name) && kind == Some("tree") && entry.get("mode").and_then(Value::as_str) == Some("040000")
            && !rows.iter().any(|r| r.id == name) && rows.len() < 256, "Invalid CustomSkins directory")?;
        let tree = entry["sha"].as_str().unwrap_or("").to_string();
        rows.push(Row { id: name.to_string(), tree, files: Vec::new(), bytes: 0 });
    }
    for entry in tree {
        let path = entry["path"].as_str().unwrap_or("");
        let Some((id, rel)) = path.split_once('/') else { continue };
        let row = rows.iter_mut().find(|r| r.id == id);
        check(row.is_some() && !rel.is_empty(), "Invalid skin root")?;
        let row = row.ok_or("Invalid skin root")?;
        let mode = entry.get("mode").and_then(Value::as_str);
        if entry.get("type").and_then(Value::as_str) == Some("tree") {
            check(mode == Some("040000") && safe_dir(rel), "Invalid subdirectory")?;
            continue;
        }
        let size = entry.get("size").and_then(Value::as_u64).filter(|s| *s > 0);
        check(entry.get("type").and_then(Value::as_str) == Some("blob") && mode == Some("100644") && safe_path(rel) && size.is_some(),
            format!("Invalid skin file: {path}"))?;
        let bytes = size.unwrap_or(0);
        row.files.push(RemoteFile { rel: rel.to_string(), oid: entry["sha"].as_str().unwrap_or("").to_string(), bytes });
        row.bytes += bytes;
    }
    rows.retain(|row| {
        let listed: Vec<(String, u64)> = row.files.iter().map(|f| (f.rel.clone(), f.bytes)).collect();
        let complete = header(&listed).and_then(|_| check(
            row.files.iter().any(|f| f.rel == "manifest.json" && f.bytes <= 262_144)
                && row.files.iter().any(|f| f.rel == format!("viewmodel/{}.pack", row.id)),
            "Missing required files"));
        if let Err(error) = &complete {
            reject(format!("{}: {error}", row.id));
        }
        complete.is_ok()
    });
    Ok(rows)
}

/// The newest snapshot of the folder; an empty one before the first skin was ever added.
pub async fn snapshot(reject: &mut (dyn FnMut(String) + Send)) -> Result<Snapshot, String> {
    let client = client();
    let api = format!("https://api.github.com/repos/{REPO}/");
    let json = |route: String, limit: usize| {
        let (client, url) = (client.clone(), format!("{api}{route}"));
        async move {
            let bytes = fetch(&client, &url, limit, Duration::from_secs(7)).await?;
            serde_json::from_slice::<Value>(&bytes).map_err(|e| e.to_string())
        }
    };
    let commits = json(format!("commits?sha={BRANCH}&path=CustomSkins&per_page=1"), 512 * 1024).await?;
    let commits = commits.as_array().filter(|c| c.len() <= 1).ok_or("Invalid skin commit response")?;
    let Some(first) = commits.first() else { return Ok(Snapshot { client, commit: String::new(), rows: Vec::new() }) };
    let commit = first.get("sha").and_then(Value::as_str).filter(|c| oid_ok(Some(c))).ok_or("Invalid skin commit")?.to_string();
    let rows = parse_tree(&json(format!("git/trees/{commit}:CustomSkins?recursive=1"), 8 * MIB).await?, reject)?;
    Ok(Snapshot { client, commit, rows })
}

impl Snapshot {
    /// One file of a skin at the pinned commit, checked against its Git blob id.
    pub async fn read(&self, id: &str, file: &RemoteFile, on_bytes: &(dyn Fn(u64) + Sync)) -> Result<Vec<u8>, String> {
        check(valid_id(id) && safe_path(&file.rel), "Invalid file path")?;
        let url = format!("https://raw.githubusercontent.com/{REPO}/{}/CustomSkins/{id}/{}", self.commit, file.rel);
        let limit = usize::try_from(file.bytes).map_err(|e| e.to_string())?;
        let data = fetch(&self.client, &url, limit, Duration::from_secs(90)).await?;
        check(data.len() as u64 == file.bytes && git_oid(&data) == file.oid, format!("Git blob checksum mismatch: {}", file.rel))?;
        on_bytes(file.bytes);
        Ok(data)
    }
}

#[cfg(test)]
#[path = "tests/github.rs"]
mod tests;
