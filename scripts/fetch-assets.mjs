// Fills in game files missing from resources/web by downloading them from the live site.
// Finds asset paths referenced by the local files (and the live /aim page), skips any file
// already present in site/, base/ or studio/, and saves the rest under base/. Never overwrites.
// New text files are scanned too, so references are followed until nothing new turns up.
//
// Usage: npm run fetch-assets                  download what is missing
//        npm run fetch-assets -- --dry-run     only list what is missing
//        npm run fetch-assets -- --verify      also compare every local file with the live one
//        npm run fetch-assets -- --verify --update
//                                              and replace files in base/ that differ (old copies
//                                              go to resources/web-backup/)
// The verify report is written to resources/verify-report.json.
// AIM_ORIGIN overrides the site (default https://aimpro.world).
import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import { WEB, WEB_BASE, WEB_SITE, WEB_STUDIO } from "./lib/paths.mjs";

const ORIGIN = (process.env.AIM_ORIGIN || "https://aimpro.world").replace(/\/$/, "");
const DRY_RUN = process.argv.includes("--dry-run");
const VERIFY = process.argv.includes("--verify");
const UPDATE = process.argv.includes("--update");
// Answered by the app itself or by Cloudflare, not files on the site.
const NOT_FILES = [/^\/api\/local\//, /^\/cdn-cgi\//, /^\/_aim_lang\//];
const CONCURRENCY = 6;
const SELF_NAME = "__self__";

const ASSET_EXT = "png|jpe?g|webp|avif|gif|svg|ico|ogg|mp3|wav|m4a|mp4|webm|glb|gltf|bin|ktx2|basis|wasm|json|js|mjs|css|woff2?|ttf|otf|webmanifest|txt|atlas|fnt|hdr|exr";
const TEXT_EXT = new Set([".js", ".mjs", ".css", ".html", ".json", ".webmanifest", ".txt", ".svg", ".atlas", ".fnt", ""]);
// Root-relative paths in quotes, backticks or url(): "/aim-maps/x.glb", url(/img/a.png)
const ABSOLUTE = new RegExp(String.raw`["'\x60(]\s*(\/[A-Za-z0-9_\-.~%@+/]+\.(?:${ASSET_EXT}))(?:[?#][^"'\x60)\s]*)?\s*["'\x60)]`, "gi");
// Relative paths in CSS url(): url(../fonts/a.woff2)
const CSS_RELATIVE = new RegExp(String.raw`url\(\s*["']?((?:\.\.?\/)?[A-Za-z0-9_\-.~%@+/]+\.(?:${ASSET_EXT}))(?:[?#][^"')]*)?["']?\s*\)`, "gi");
// Same-origin absolute URLs: "https://aimpro.world/aim-maps/x.glb"
const SAME_ORIGIN = new RegExp(String.raw`${ORIGIN.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}(\/[A-Za-z0-9_\-.~%@+/]+\.(?:${ASSET_EXT}))`, "gi");

function* files(dir) {
  if (!fs.existsSync(dir)) return;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) yield* files(full);
    else yield full;
  }
}

function decode(urlPath) {
  try { return decodeURIComponent(urlPath); } catch { return urlPath; }
}

/** Whether the server would already answer this URL path from local files. */
function present(urlPath) {
  const rel = decode(urlPath).replace(/^\/+/, "");
  if (rel.split("/").includes("..")) return true; // never leave the web folder
  if (rel.startsWith("studio/") && fs.existsSync(path.join(WEB_STUDIO, rel.slice(7)))) return true;
  if (fs.existsSync(path.join(WEB_SITE, rel))) return true;
  const base = path.join(WEB_BASE, rel);
  if (fs.existsSync(base)) return true;
  return fs.existsSync(base + ".__file__");
}

/** URL path a local file is served at (null for files outside base/site/studio). */
function servedAt(file) {
  for (const [root, prefix] of [[WEB_SITE, ""], [WEB_BASE, ""], [WEB_STUDIO, "/studio"]]) {
    const rel = path.relative(root, file);
    if (!rel.startsWith("..") && !path.isAbsolute(rel)) {
      let url = prefix + "/" + rel.split(path.sep).join("/");
      if (url.endsWith("/" + SELF_NAME)) url = url.slice(0, -SELF_NAME.length - 1);
      return url.replace(/\.__file__$/, "");
    }
  }
  return null;
}

/** Asset URL paths referenced in a text document served at `from`. */
function references(text, from) {
  const found = new Set();
  for (const m of text.matchAll(ABSOLUTE)) found.add(m[1]);
  for (const m of text.matchAll(SAME_ORIGIN)) found.add(m[1]);
  if (from && /\.css$/i.test(from)) {
    for (const m of text.matchAll(CSS_RELATIVE)) {
      if (m[1].startsWith("/")) continue;
      found.add(new URL(m[1], "http://x" + from).pathname);
    }
  }
  return [...found].filter((u) => !u.startsWith("//") && !u.includes("${"));
}

function isText(file) {
  const ext = path.extname(file).toLowerCase();
  if (TEXT_EXT.has(ext)) return true;
  return ext === ".__file__" || path.basename(file) === SELF_NAME;
}

const wanted = new Set();
const queue = [];
function consider(url) {
  url = url.replace(/\/{2,}/g, "/");
  if (wanted.has(url) || NOT_FILES.some((re) => re.test(url))) return;
  wanted.add(url);
  if (!present(url)) queue.push(url);
}

// Seeds: every URL in site_meta.json and every reference in the local text files.
const metaFile = path.join(WEB, "site_meta.json");
if (fs.existsSync(metaFile)) for (const url of Object.keys(JSON.parse(fs.readFileSync(metaFile, "utf8")))) consider(url);
let scanned = 0;
for (const root of [WEB_SITE, WEB_BASE, WEB_STUDIO]) {
  for (const file of files(root)) {
    if (!isText(file) || fs.statSync(file).size > 20 * 1024 * 1024) continue;
    scanned++;
    for (const url of references(fs.readFileSync(file, "utf8"), servedAt(file))) consider(url);
  }
}

// Also the live game page, so assets added in a newer build are found.
try {
  const res = await fetch(ORIGIN + "/aim");
  if (res.ok) for (const url of references(await res.text(), "/aim")) consider(url);
  else console.warn(`live /aim answered ${res.status}; using local references only`);
} catch (e) {
  console.warn(`could not reach ${ORIGIN}: ${e.message}`);
}

console.log(`${scanned} local files scanned, ${wanted.size} asset paths referenced, ${queue.length} missing`);
if (DRY_RUN) {
  for (const url of queue) console.log("  " + decode(url));
  if (!VERIFY) process.exit(0);
}

const saved = [];
const failed = [];
async function download(url) {
  const res = await fetch(ORIGIN + url, { redirect: "follow" });
  if (!res.ok) { failed.push(`${res.status}  ${decode(url)}`); return; }
  const body = Buffer.from(await res.arrayBuffer());
  const target = path.join(WEB_BASE, decode(url).replace(/^\/+/, ""));
  if (!path.resolve(target).startsWith(path.resolve(WEB_BASE) + path.sep)) return;
  if (fs.existsSync(target)) return;
  fs.mkdirSync(path.dirname(target), { recursive: true });
  fs.writeFileSync(target, body);
  saved.push(decode(url));
  if (isText(target)) for (const ref of references(body.toString("utf8"), url)) consider(ref);
}

// Workers pull from the queue until it is empty and none are still downloading (new refs refill it).
let active = 0;
if (!DRY_RUN) await Promise.all(Array.from({ length: CONCURRENCY }, async () => {
  for (;;) {
    const url = queue.shift();
    if (url === undefined) {
      if (active === 0) return;
      await new Promise((r) => setTimeout(r, 50));
      continue;
    }
    active++;
    try { await download(url); } catch (e) { failed.push(`${e.message}  ${decode(url)}`); }
    active--;
  }
}));

if (!DRY_RUN) console.log(`${saved.length} files saved to resources/web/base, ${failed.length} failed`);
for (const s of saved.slice(0, 60)) console.log("  + " + s);
if (saved.length > 60) console.log(`  … and ${saved.length - 60} more`);
for (const f of failed.slice(0, 60)) console.log("  ! " + f);
if (saved.length) console.log("Run `npm run prepare-game` so the build picks up the new files.");

if (VERIFY) await verify();

/** Compares every local file with the live site and reports (or, with --update, fixes) differences. */
async function verify() {
  const sha = (buf) => crypto.createHash("sha256").update(buf).digest("hex");
  const local = [];
  for (const root of [WEB_SITE, WEB_BASE, WEB_STUDIO]) {
    for (const file of files(root)) {
      const url = servedAt(file);
      if (url && !file.endsWith("source.json") && !NOT_FILES.some((re) => re.test(url))) local.push({ url, file });
    }
  }
  // site/ wins over base/ for the same URL, as in the server: compare only the file actually served.
  const seen = new Set();
  const items = local.filter(({ url }) => !seen.has(url) && seen.add(url));
  const report = { origin: ORIGIN, checked: items.length, same: 0, different: [], notOnLive: [], errors: [] };
  let next = 0, done = 0;
  await Promise.all(Array.from({ length: CONCURRENCY }, async () => {
    while (next < items.length) {
      const { url, file } = items[next++];
      try {
        const res = await fetch(ORIGIN + url.split("/").map(encodeURIComponent).join("/"), { redirect: "follow" });
        if (!res.ok) { report.notOnLive.push({ url, status: res.status }); await res.arrayBuffer(); }
        else {
          const live = Buffer.from(await res.arrayBuffer());
          const mine = fs.readFileSync(file);
          if (sha(live) === sha(mine)) report.same++;
          else {
            const entry = { url, file: path.relative(WEB, file), localBytes: mine.length, liveBytes: live.length, updated: false };
            if (UPDATE && file.startsWith(WEB_BASE + path.sep)) {
              const backup = path.join(WEB, "..", "web-backup", path.relative(WEB, file));
              fs.mkdirSync(path.dirname(backup), { recursive: true });
              fs.copyFileSync(file, backup);
              fs.writeFileSync(file, live);
              entry.updated = true;
            }
            report.different.push(entry);
          }
        }
      } catch (e) {
        report.errors.push({ url, error: e.message });
      }
      if (++done % 200 === 0) console.log(`  verified ${done}/${items.length}`);
    }
  }));
  const out = path.join(WEB, "..", "verify-report.json");
  fs.writeFileSync(out, JSON.stringify(report, null, 2));
  console.log(`verify: ${report.checked} checked, ${report.same} identical, ${report.different.length} differ, ` +
    `${report.notOnLive.length} not on live site, ${report.errors.length} errors`);
  for (const d of report.different.slice(0, 40)) console.log(`  ~ ${d.url}  (${d.localBytes} local / ${d.liveBytes} live)${d.updated ? "  updated" : ""}`);
  if (report.different.length > 40) console.log(`  … see ${out}`);
  console.log(`report: ${out}`);
}
