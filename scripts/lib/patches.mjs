// Pre-applies the source patches the Electron shell made while serving files.
//
// The upstream entry point (resources/upstream/worker-test-main.cjs) wraps fs.readFileSync and rewrites a few game
// bundles on the fly (worker-thread engine hooks, release-only tweaks). Instead of re-typing those
// string patches in Rust, the exact upstream patch function is loaded here and run once at build
// time; its output is written to gen/overlay, which the Rust server serves ahead of site/ and base/.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { GEN_OVERLAY, UPSTREAM, WEB_BASE, WEB_SITE, urlPathOf } from "./paths.mjs";

const PATCH_START = "fs.readFileSync=function";
const PATCH_END = "\nconst {app}=require('electron');";
const TARGETS = new Set([
  "BiMsX6Xn.js", "Dc2Dm9E6.js", "OkAdunfX.js", "threaded-game-bridge.mjs",
  "recording-clock.mjs", "arcane-sheriff.mjs", "scenario-loading.mjs",
]);
// main.js adds one call to the frame loop so the shooting-error graph receives every shot.
const SHOT_LOOP = {
  file: "OkAdunfX.js",
  from: 'xe.kind==="shot"&&(Kt.push(xe.tick*ve)',
  to: 'xe.kind==="shot"&&(window.__aimShot?.(xe),Kt.push(xe.tick*ve)',
};

/** Loads upstream's readFileSync patch function, configured as an installed ("packaged") build. */
function loadUpstreamPatcher() {
  const source = fs.readFileSync(path.join(UPSTREAM, "worker-test-main.cjs"), "utf8");
  const start = source.indexOf(PATCH_START);
  const end = source.indexOf(PATCH_END, start);
  if (start < 0 || end < 0) throw new Error("worker-test-main.cjs changed: patch block not found");
  const shim = {};
  const read = fs.readFileSync.bind(fs);
  new Function("fs", "assert", "PACKAGED", "read", source.slice(start, end))(shim, assert, true, read);
  return (file) => shim.readFileSync(file, "utf8");
}

function* walk(dir) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) yield* walk(full);
    else if (TARGETS.has(entry.name)) yield full;
  }
}

function applyShotLoop(text, file) {
  if (path.basename(file) !== SHOT_LOOP.file) return text;
  if (!text.includes(SHOT_LOOP.from)) console.warn(`shot graph anchor missing in ${file}`);
  return text.replace(SHOT_LOOP.from, SHOT_LOOP.to);
}

function writeOverlay(urlPath, text) {
  const out = path.join(GEN_OVERLAY, ...urlPath.split("/").filter(Boolean));
  fs.mkdirSync(path.dirname(out), { recursive: true });
  fs.writeFileSync(out, text);
}

/** Writes every patched bundle to gen/overlay. Returns the URL paths written. */
export function buildOverlay() {
  const patch = loadUpstreamPatcher();
  const written = [];
  const served = new Set();
  // site/ files: upstream patches + the shot-graph hook.
  for (const file of walk(WEB_SITE)) {
    const urlPath = urlPathOf(WEB_SITE, file);
    const original = fs.readFileSync(file, "utf8");
    const patched = applyShotLoop(patch(file), file);
    served.add(urlPath);
    if (patched !== original) { writeOverlay(urlPath, patched); written.push(urlPath); }
  }
  // base/ frame loops that site/ does not override still get the shot-graph hook.
  for (const file of walk(WEB_BASE)) {
    const urlPath = urlPathOf(WEB_BASE, file);
    if (served.has(urlPath) || path.basename(file) !== SHOT_LOOP.file) continue;
    const original = fs.readFileSync(file, "utf8");
    const patched = applyShotLoop(original, file);
    if (patched !== original) { writeOverlay(urlPath, patched); written.push(urlPath); }
  }
  return written;
}
