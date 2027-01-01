// Pre-applies the source patches the Electron shell made while serving files.
//
// 1. Upstream's entry point (resources/upstream/worker-test-main.cjs) wraps fs.readFileSync and rewrites a few
//    game bundles on the fly (worker-thread engine hooks, release-only tweaks). Instead of re-typing those string
//    patches in Rust, the exact upstream patch function is loaded here and run once at build time.
// 2. main.js edits two bundles as it serves them (SERVE_PATCHES below).
// The output goes to gen/overlay, which the Rust server serves ahead of site/ and base/.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { GEN_OVERLAY, UPSTREAM, WEB_BASE, WEB_SITE, urlPathOf } from "./paths.mjs";

export const PATCH_SOURCE = "worker-test-main.cjs";
const PATCH_START = "fs.readFileSync=function";
const PATCH_END = "\nconst {app}=require('electron');";
const UPSTREAM_TARGETS = [
  "BiMsX6Xn.js", "Dc2Dm9E6.js", "OkAdunfX.js", "threaded-game-bridge.mjs",
  "recording-clock.mjs", "arcane-sheriff.mjs", "scenario-loading.mjs",
];

/** Keeps a player's drill title untranslated in the round view, even if it is a dictionary word ("Tracking"). */
function markSceneTitles(source) {
  for (const [tag, props, title, brief] of [
    ["div", "Kl", "cf['value']['name']", "cf['value']"],
    ["h1", "null", "cf['value']['name']", "cf['value']"],
    ["h2", "null", "cA['value']", "cd['value']"],
  ]) {
    const attrs = `{...${props},'data-aim-no-translate':window.__aimLang?.sceneTitleAttr?.(${brief})}`;
    source = source.replace(`bz('${tag}',${props},bC(${title}),0x1)`,
      `bz('${tag}',${attrs},bC(${title}),0x9,['data-aim-no-translate'])`);
  }
  return source;
}

const WORKSHOP_TAB = 't("button",{class:q(["hall-tab",{"is-active":e.activeView==="pw"}]),type:"button",'
  + '"aria-current":e.view==="pw"?"page":void 0,"data-action":"tab-pw",onClick:u[2]||(u[2]=v=>n("update:view","pw"))},'
  + '[u[10]||(u[10]=L(" Community Workshop ",-1)),e.pwDot?(s(),i("span",gm)):w("",!0)],10,km),';
const WORKSHOP_FAVORITES = ',{id:"pw",label:"Community Workshop"}';

/** Edits to bundles, by bundle file name (upstream's main.js makes the first two while serving). `anchor` is checked so an upstream change is noticed. */
const SERVE_PATCHES = [
  { // the shooting-error graph receives every shot from the frame loop
    name: "shot graph", file: "OkAdunfX.js", anchor: 'xe.kind==="shot"&&(Kt.push(xe.tick*ve)',
    apply: (s) => s.replace('xe.kind==="shot"&&(Kt.push(xe.tick*ve)', 'xe.kind==="shot"&&(window.__aimShot?.(xe),Kt.push(xe.tick*ve)'),
  },
  { name: "scene titles", file: "Hwnlm6zD.js", anchor: "bC(cf['value']['name']),0x1)", apply: markSceneTitles },
  // AimPro has no Community Workshop (online only): its top-bar tab and its Favorites tab are removed.
  { name: "no workshop tab", file: "ChJ6FlD4.js", anchor: WORKSHOP_TAB, apply: (s) => s.replace(WORKSHOP_TAB, "") },
  { name: "no workshop favorites", file: "ChJ6FlD4.js", anchor: WORKSHOP_FAVORITES, apply: (s) => s.replace(WORKSHOP_FAVORITES, "") },
];
const TARGETS = new Set([...UPSTREAM_TARGETS, ...SERVE_PATCHES.map((p) => p.file)]);

/** Loads upstream's readFileSync patch function, configured as an installed ("packaged") build. */
function loadUpstreamPatcher() {
  const source = fs.readFileSync(path.join(UPSTREAM, PATCH_SOURCE), "utf8");
  const start = source.indexOf(PATCH_START);
  const end = source.indexOf(PATCH_END, start);
  if (start < 0 || end < 0) throw new Error(`${PATCH_SOURCE} changed: patch block not found`);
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

function applyServePatches(text, file) {
  for (const patch of SERVE_PATCHES.filter((p) => p.file === path.basename(file))) {
    if (!text.includes(patch.anchor)) console.warn(`${patch.name}: anchor missing in ${file}`);
    text = patch.apply(text);
  }
  return text;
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
  const emit = (root, file, patched) => {
    const urlPath = urlPathOf(root, file);
    served.add(urlPath);
    if (patched !== fs.readFileSync(file, "utf8")) { writeOverlay(urlPath, patched); written.push(urlPath); }
  };
  // site/ files: upstream's patches, then main.js's.
  for (const file of walk(WEB_SITE)) emit(WEB_SITE, file, applyServePatches(patch(file), file));
  // base/ bundles that site/ does not override still get main.js's patches.
  for (const file of walk(WEB_BASE)) {
    if (served.has(urlPathOf(WEB_BASE, file)) || !SERVE_PATCHES.some((p) => p.file === path.basename(file))) continue;
    emit(WEB_BASE, file, applyServePatches(fs.readFileSync(file, "utf8"), file));
  }
  return written;
}
