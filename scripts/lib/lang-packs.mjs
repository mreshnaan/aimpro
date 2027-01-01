// Language packs (gen/lang/<code>.js) and the loader that picks one at the top of every game page.
// Same as upstream main.js: a pack is window.__aimLangPack = { code, strings, stockDrills, css } followed by
// the page-side translator (i18n/runtime.js).
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { GEN_LANG, TRAINING_SET, UPSTREAM, WEB_BASE } from "./paths.mjs";
import { LANG_CODES } from "./ui-sources.mjs";
import { rebrand } from "./brand.mjs";

const LANG_PACK_URL = "/_aim_lang/";
const WORKSHOP_LIST = "prod-api/api/v1/public/val/aimlab/workshop";
const { cssContentRules } = createRequire(import.meta.url)(path.join(UPSTREAM, "i18n", "css-content.cjs"));

const readJson = (file, fallback) => {
  try { return JSON.parse(fs.readFileSync(file, "utf8")); } catch (err) { console.warn(`${file}: ${err.message}`); return fallback; }
};

/** A file of the original site, as the server finds it (plain, `<name>.__file__`, or `<name>/__self__`). */
function baseFile(urlPath) {
  const plain = path.join(WEB_BASE, ...urlPath.split("/"));
  return [plain, `${plain}.__file__`, path.join(plain, "__self__")].find((f) => fs.existsSync(f) && fs.statSync(f).isFile());
}

/** Russian keeps the stock drill names it knows (shareCode -> English name) apart from player-made titles. */
function stockDrills() {
  const file = baseFile(WORKSHOP_LIST);
  const targets = file ? readJson(file, {}).data || [] : [];
  const bundled = readJson(TRAINING_SET, { items: [] }).items;
  return Object.fromEntries([...targets, ...bundled].map((item) => [item.shareCode, item.name]));
}

/** `<script>` for the top of <head>: sets <html lang> and loads the saved language's pack. */
export function langHead() {
  const codes = JSON.stringify(LANG_CODES);
  return `<script>(() => { let c = "en";
try { const saved = localStorage.getItem("aim-ui-lang"); if (${codes}.includes(saved)) c = saved; } catch {}
document.documentElement.lang = c === "zh" ? "zh-CN" : c;
if (c !== "en") document.write('<script src="${LANG_PACK_URL}' + c + '.js"><\\/script>');
else window.__aimLang = { ready: true, code: "en", t: s => s, protect() {} }; })();</script>`;
}

/** Writes gen/lang/<code>.js for every language but English. `css` is the injected stylesheet text. */
export function buildLanguagePacks(css) {
  fs.mkdirSync(GEN_LANG, { recursive: true });
  const runtime = rebrand(fs.readFileSync(path.join(UPSTREAM, "i18n", "runtime.js"), "utf8"));
  const cssRules = cssContentRules(css);
  for (const code of LANG_CODES.filter((c) => c !== "en")) {
    const strings = JSON.parse(rebrand(JSON.stringify(readJson(path.join(UPSTREAM, "i18n", `${code}.json`), {}))));
    const pack = { code, strings, stockDrills: code === "ru" ? stockDrills() : undefined, css: cssRules };
    const text = JSON.stringify(pack).replace(/</g, "\\u003c");
    fs.writeFileSync(path.join(GEN_LANG, `${code}.js`), `window.__aimLangPack = ${text};\n${runtime}`);
  }
}
