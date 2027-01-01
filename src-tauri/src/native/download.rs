//! Fetches manifest entries from the release packs (port of upstream `downloadRanges`). GitHub's CDN
//! caps each connection, so every range comes in 4 MB pieces over 8 connections, 3 ranges at a time.
//! Each file is unzipped, checked (size + sha256) and written atomically, so a cut download never
//! leaves a broken file and finished files stay finished.

use super::manifest::{group_ranges, Entry, Range};
use crate::util::fsx::write_bytes_atomic;
use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

const CONNECTIONS: usize = 8;
const PIECE: u64 = 4 << 20;
const TRIES: u32 = 4;
const STALL: Duration = Duration::from_secs(60);

/// Shared by every piece of one download: progress in bytes and the cancel switch.
#[derive(Clone)]
pub struct Job {
    pub client: reqwest::Client,
    pub root: PathBuf,
    pub done: Arc<AtomicU64>,
    pub total: Arc<AtomicU64>,
    pub cancel: Arc<AtomicBool>,
}

impl Job {
    pub fn new(root: PathBuf) -> Self {
        Self {
            client: reqwest::Client::builder().user_agent("AimPro").build().unwrap_or_default(),
            root,
            done: Arc::default(),
            total: Arc::default(),
            cancel: Arc::default(),
        }
    }

    fn check_cancel(&self) -> Result<(), String> {
        if self.cancel.load(Ordering::Relaxed) { Err("cancelled".into()) } else { Ok(()) }
    }
}

/// Entries whose file is missing or has the wrong size (the same check upstream runs at every start).
pub fn missing(root: &Path, entries: &[Entry]) -> Vec<Entry> {
    entries
        .iter()
        .filter(|e| std::fs::metadata(root.join(&e.path)).map_or(true, |m| !m.is_file() || m.len() != e.size))
        .cloned()
        .collect()
}

/// Downloads `entries` into `job.root`. `job.done` / `job.total` count the bytes to fetch.
pub async fn download(job: &Job, entries: Vec<Entry>) -> Result<(), String> {
    let ranges = group_ranges(entries);
    job.done.store(0, Ordering::Relaxed);
    job.total.store(ranges.iter().map(|r| r.end - r.start).sum(), Ordering::Relaxed);
    let queue = Arc::new(Mutex::new(ranges.into_iter()));
    let slots = Arc::new(Semaphore::new(CONNECTIONS));
    let worker = || {
        let (queue, slots) = (queue.clone(), slots.clone());
        async move {
            loop {
                let next = queue.lock().map_err(|_| "download queue poisoned")?.next();
                let Some(range) = next else { return Ok::<(), String>(()) };
                let body = fetch_range(job, &range, &slots).await?;
                let root = job.root.clone();
                tokio::task::spawn_blocking(move || write_range(&root, &range, &body))
                    .await
                    .map_err(|e| e.to_string())??;
            }
        }
    };
    // The first failure ends the other two (try_join drops them).
    tokio::try_join!(worker(), worker(), worker())?;
    Ok(())
}

// shortcut: a range (up to one whole file, at most ~400 MB for a map) is held in memory before its check;
// stream large files to disk if memory use becomes a problem on small PCs.
async fn fetch_range(job: &Job, range: &Range, slots: &Arc<Semaphore>) -> Result<Vec<u8>, String> {
    let url = range.url();
    let mut set = JoinSet::new();
    let mut count = 0;
    let mut a = range.start;
    while a < range.end {
        let b = (a + PIECE).min(range.end);
        let (job, url, slots, index) = (job.clone(), url.clone(), slots.clone(), count);
        set.spawn(async move {
            let _slot = slots.acquire_owned().await.map_err(|e| e.to_string())?;
            piece(&job, &url, a, b).await.map(|bytes| (index, bytes))
        });
        count += 1;
        a = b;
    }
    let mut parts = vec![Vec::new(); count];
    while let Some(joined) = set.join_next().await {
        let (index, bytes) = joined.map_err(|e| e.to_string())??;
        parts[index] = bytes;
    }
    Ok(parts.concat())
}

/// Bytes `a..b` of `url`, retried a few times; progress is taken back for a failed try.
async fn piece(job: &Job, url: &str, a: u64, b: u64) -> Result<Vec<u8>, String> {
    for attempt in 1..=TRIES {
        job.check_cancel()?;
        let got = AtomicU64::new(0);
        match piece_once(job, url, a, b, &got).await {
            Ok(bytes) => return Ok(bytes),
            Err(error) => {
                job.done.fetch_sub(got.load(Ordering::Relaxed), Ordering::Relaxed);
                if attempt == TRIES || job.cancel.load(Ordering::Relaxed) {
                    return Err(error);
                }
                log::warn!("native download: {error}; retrying");
                tokio::time::sleep(Duration::from_millis(1500 * u64::from(attempt))).await;
            }
        }
    }
    unreachable!("the last try returns")
}

async fn piece_once(job: &Job, url: &str, a: u64, b: u64, got: &AtomicU64) -> Result<Vec<u8>, String> {
    let request = job.client.get(url).header("Range", format!("bytes={a}-{}", b - 1)).send();
    let mut response = tokio::time::timeout(STALL, request).await.map_err(|_| "no answer")?.map_err(|e| e.to_string())?;
    let expected = format!("bytes {a}-{}/", b - 1);
    let range_ok = response.headers().get("content-range").and_then(|v| v.to_str().ok()).is_some_and(|v| v.starts_with(&expected));
    if response.status().as_u16() != 206 || !range_ok {
        return Err(format!("GitHub answered {} for a game file", response.status()));
    }
    let want = usize::try_from(b - a).map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(want);
    loop {
        job.check_cancel()?;
        let chunk = tokio::time::timeout(STALL, response.chunk()).await.map_err(|_| "download stalled")?.map_err(|e| e.to_string())?;
        let Some(chunk) = chunk else { break };
        if out.len() + chunk.len() > want {
            return Err("a game file download was too large".into());
        }
        out.extend_from_slice(&chunk);
        got.fetch_add(chunk.len() as u64, Ordering::Relaxed);
        job.done.fetch_add(chunk.len() as u64, Ordering::Relaxed);
    }
    if out.len() != want {
        return Err("a game file download was cut off".into());
    }
    Ok(out)
}

fn write_range(root: &Path, range: &Range, body: &[u8]) -> Result<(), String> {
    for f in &range.files {
        let start = usize::try_from(f.offset - range.start).map_err(|e| e.to_string())?;
        let raw = &body[start..start + usize::try_from(f.length).map_err(|e| e.to_string())?];
        let data = unpack_checked(raw, f).ok_or_else(|| format!("{} arrived damaged", f.path))?;
        write_bytes_atomic(&root.join(&f.path), &data).map_err(|e| format!("could not save {}: {e}", f.path))?;
    }
    Ok(())
}

/// The file's bytes if they unpack to the right size and sha256.
fn unpack_checked(raw: &[u8], f: &Entry) -> Option<Vec<u8>> {
    let data = if f.gz {
        let mut out = Vec::new();
        GzDecoder::new(raw).take(f.size + 1).read_to_end(&mut out).ok()?;
        out
    } else {
        raw.to_vec()
    };
    (data.len() as u64 == f.size && hex::encode(Sha256::digest(&data)) == f.sha256).then_some(data)
}

#[cfg(test)]
#[path = "tests/download.rs"]
mod tests;
