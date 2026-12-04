// Builds the HTML fragments the Rust server injects into game pages, and the language packs.
//
// Electron inserted the theme CSS and UI scripts into the window after load. The Tauri shell builds
// them into the served HTML instead (the same thing upstream already does for its browser view).
// Online-only parts are left out: Community Workshop (Discord), the GitHub updater, and test tools.
import fs from "node:fs";
import path from "node:path";
import { GAME_APP, GEN_INJECT, GEN_LANG, SHELL } from "./paths.mjs";

export const LANG_CODES = ["en", "ko", "ja", "zh"];
const LANG_PACK_URL = "/_aim_lang/";

const STYLES = ["ui.css", "theme-esports.css", "offline.css", "valorant-import.css"];
const STARTUP_SCRIPT = ["STARTUP SCREEN", "startup-screen.js"];
const UI_SCRIPTS = [
  ["PAGE WATCH", "page-watch.js"],
  ["LANGUAGE", "language.js"],
  ["SNIPER SCOPES", "sniper-scopes.js"],
  ["FAN AUDIO", "fan-audio.js"],
  ["ADVANCED TRACERS", "advanced-tracers.js"],
  ["LOCAL CUSTOMIZATION", "local-customization.js"],
  ["HIT SOUND", "hit-sound.js"],
  ["ANGLE AIDS", "angle-aids.js"],
  ["PLAYER TOOLS", "player-tools.js"],
  ["INTERFACE MODE", "interface-mode.js"],
  ["EXIT BUTTON", "exit-button.js"],
  ["FRAME METER", "frame-meter.js"],
  ["VIDEO SETTINGS", "video-settings.js"],
  ["LOBBY BAR", "lobby-bar.js"],
  ["COLLECTION", "collection.js"],
  ["TARGET WORKSHOP", "target-workshop.js"],
  ["ENEMY RANK CARDS", "enemy-rank-cards.js"],
  ["AGENT PICKER", "agent-picker.js"],
  ["SCOPE ZOOM SETTING", "scope-zoom-setting.js"],
  ["STUDIO LAUNCH", "studio-launch.js"],
  ["SHOT GRAPH", "shooting-error.js"],
  ["VALORANT IMPORT", ["valorant-import.js", "valorant-import-ui.js"]],
  ["BRAND NAME", "brand-name.js"],
];

const readApp = (name) => fs.readFileSync(path.join(GAME_APP, name), "utf8");
const readSources = (files) => [].concat(files).map(readApp).join("\n");
// Keeps inlined CSS/JS from closing its own <style>/<script> element early.
const noCloseTag = (text, tag) => text.replace(new RegExp(`</${tag}`, "gi"), `<\\/${tag}`);
// Same isolation as upstream: one failing UI script never stops the others.
const guarded = (name, source) =>
  `try {\n${source}\n} catch (err) { console.error(${JSON.stringify(name)} + ":", err); }`;
const scriptTag = (source) => `<script>${noCloseTag(source, "script")}</script>`;

/** Upstream's HIDE_CSS (ad slots, author credit) is reused verbatim from main.js. */
function hideCss() {
  const match = /const HIDE_CSS = `([\s\S]*?)`;/.exec(readApp("main.js"));
  if (!match) throw new Error("main.js changed: HIDE_CSS not found");
  return match[1];
}

function langHead() {
  const codes = JSON.stringify(LANG_CODES);
  return `<script>(() => { let c = "en"; try { c = localStorage.getItem("aim-ui-lang") || "en"; } catch {}
if (c !== "en" && ${codes}.includes(c)) document.documentElement.lang = c === "zh" ? "zh-CN" : c;
if (c !== "en" && ${codes}.includes(c)) document.write('<script src="${LANG_PACK_URL}' + c + '.js"><\\/script>');
else window.__aimLang = { ready: true, code: "en", t: s => s, protect() {} }; })();</script>`;
}

function langPack(code, runtime) {
  let strings = {};
  try { strings = JSON.parse(readApp(path.join("i18n", `${code}.json`))); }
  catch (err) { console.warn(`language ${code}: ${err.message}`); }
  const pack = JSON.stringify({ code, strings }).replace(/</g, "\\u003c");
  return `window.__aimLangPack = ${pack};\n${runtime}`;
}

function write(dir, name, text) {
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, name), text);
}

/** Writes gen/inject/*.html and gen/lang/*.js. */
export function buildInjections() {
  // This build's own overrides (shell/overrides.css) come last, so they win.
  const overrides = fs.readFileSync(path.join(SHELL, "overrides.css"), "utf8");
  const css = [hideCss(), ...STYLES.map(readApp), overrides].join("\n");
  const startup = scriptTag(guarded(STARTUP_SCRIPT[0], readApp(STARTUP_SCRIPT[1])));
  const batch = UI_SCRIPTS.map(([name, files]) => guarded(name, readSources(files))).join("\n");
  write(GEN_INJECT, "head.html", `<style id="aim-desktop-theme">${noCloseTag(css, "style")}</style>`);
  write(GEN_INJECT, "body.html", startup + scriptTag(batch));
  write(GEN_INJECT, "studio-body.html", startup);
  write(GEN_INJECT, "lang-head.html", langHead());
  const runtime = readApp(path.join("i18n", "runtime.js"));
  for (const code of LANG_CODES.filter((c) => c !== "en")) write(GEN_LANG, `${code}.js`, langPack(code, runtime));
}
