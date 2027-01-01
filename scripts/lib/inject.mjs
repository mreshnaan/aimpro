// Builds the HTML fragments the Rust server injects into game pages, and the language packs.
//
// Electron inserted the theme CSS and UI scripts into the window after load. The Tauri shell builds
// them into the served HTML instead (the same thing upstream already does for its browser view).
// What is included, and what is left out and why: lib/ui-sources.mjs.
import fs from "node:fs";
import path from "node:path";
import { GEN_INJECT, SHELL, UPSTREAM } from "./paths.mjs";
import { STARTUP_SCRIPT, STYLES, UI_SCRIPTS } from "./ui-sources.mjs";
import { buildLanguagePacks, langHead } from "./lang-packs.mjs";
import { rebrand } from "./brand.mjs";

/** AimPro's own files, injected after upstream's so they win. */
const SHELL_STYLE = "overrides.css";
const SHELL_SCRIPTS = [["BRAND NAME", "brand-name.js"], ["NATIVE ENGINE", "native-engine.js"], ["NATIVE WATCH", "native-watch.js"]];

const read = (dir, name) => fs.readFileSync(path.join(dir, name), "utf8");
const readUpstream = (files) => [].concat(files).map((f) => rebrand(read(UPSTREAM, f))).join("\n");
// Keeps inlined CSS/JS from closing its own <style>/<script> element early.
const noCloseTag = (text, tag) => text.replace(new RegExp(`</${tag}`, "gi"), `<\\/${tag}`);
// Same isolation as upstream: one failing UI script never stops the others.
const guarded = (name, source) =>
  `try {\n${source}\n} catch (err) { console.error(${JSON.stringify(name)} + ":", err); }`;
const scriptTag = (source) => `<script>${noCloseTag(source, "script")}</script>`;

function write(name, text) {
  fs.mkdirSync(GEN_INJECT, { recursive: true });
  fs.writeFileSync(path.join(GEN_INJECT, name), text);
}

/** Writes gen/inject/*.html and gen/lang/*.js. */
export function buildInjections() {
  const css = [readUpstream(STYLES), read(SHELL, SHELL_STYLE)].join("\n");
  const startup = scriptTag(guarded(STARTUP_SCRIPT[0], readUpstream(STARTUP_SCRIPT[1])));
  const upstream = UI_SCRIPTS.map(([name, files]) => guarded(name, readUpstream(files)));
  const own = SHELL_SCRIPTS.map(([name, file]) => guarded(name, read(SHELL, file)));
  write("head.html", `<style id="aim-desktop-theme">${noCloseTag(css, "style")}</style>`);
  write("body.html", startup + scriptTag([...upstream, ...own].join("\n")));
  write("studio-body.html", startup);
  write("lang-head.html", langHead());
  write("collection-ids.json", JSON.stringify(collectionIds()));
  buildLanguagePacks(css);
}

/** The Collection's own weapon and skin ids: custom skin folders may not take them (src-tauri/src/skins). */
function collectionIds() {
  const source = readUpstream("collection.js");
  return [...new Set([...source.matchAll(/\bid["']?\s*:\s*["']([a-z0-9_-]+)["']/g)].map((m) => m[1]))].sort();
}
