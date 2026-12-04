// Requests every file the game ships (resources/web: base, site, studio) from the running
// app's server and reports any that fail, so a migration or cleanup can't silently drop an asset.
// Usage: start openVaim, then `npm run check-assets` (AIM_PORT if not 8000).
import fs from "node:fs";
import path from "node:path";
import { WEB_BASE, WEB_SITE, WEB_STUDIO, urlPathOf } from "./lib/paths.mjs";

const ORIGIN = `http://localhost:${process.env.AIM_PORT || 8000}`;
const CONCURRENCY = 24;
const SELF_NAME = "__self__";

function* files(dir) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) yield* files(full);
    else yield full;
  }
}

/** URL paths the server answers for every shipped file (a folder's __self__ is served at the folder). */
function urlPaths() {
  const urls = new Set();
  for (const file of files(WEB_BASE)) {
    const url = urlPathOf(WEB_BASE, file);
    urls.add(path.basename(file) === SELF_NAME ? url.slice(0, -SELF_NAME.length - 1) : url);
  }
  for (const file of files(WEB_SITE)) if (!file.endsWith("source.json")) urls.add(urlPathOf(WEB_SITE, file));
  for (const file of files(WEB_STUDIO)) urls.add("/studio" + urlPathOf(WEB_STUDIO, file));
  return [...urls].map((u) => u.split("/").map(encodeURIComponent).join("/"));
}

async function check(url) {
  const first = await fetch(ORIGIN + url, { redirect: "manual" });
  await first.arrayBuffer();
  const tag = first.headers.get("etag");
  let revalidated = null;
  if (tag) {
    const second = await fetch(ORIGIN + url, { headers: { "if-none-match": tag }, redirect: "manual" });
    await second.arrayBuffer();
    revalidated = second.status === 304;
  }
  return { url, status: first.status, revalidated };
}

const urls = urlPaths();
const results = [];
let next = 0;
await Promise.all(Array.from({ length: CONCURRENCY }, async () => {
  while (next < urls.length) results.push(await check(urls[next++]).catch((e) => ({ url: urls[next - 1], status: String(e) })));
}));

// Removed on purpose (account/workshop features), answered locally or redirected: not failures.
const expected = (r) => r.status === 200 || (r.status >= 300 && r.status < 400);
const failed = results.filter((r) => !expected(r));
const tagged = results.filter((r) => r.revalidated !== null);
console.log(`${results.length} files requested: ${results.length - failed.length} OK, ${failed.length} failed`);
console.log(`${tagged.filter((r) => r.revalidated).length}/${tagged.length} repeat loads answered 304 (not re-sent)`);
for (const r of failed.slice(0, 40)) console.log(`  ${r.status}  ${decodeURIComponent(r.url)}`);
process.exitCode = failed.length ? 1 : 0;
