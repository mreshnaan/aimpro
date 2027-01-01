// Updates the game files and upstream UI sources from AimPro's copy of open-aim
// (github.com/mreshnaan/open-aim-backup, mirrored with permission from github.com/unkwsr/open-aim).
// Downloads only the folders this build uses into a temporary clone, then replaces
//   resources/web       base/, site/ (upstream app/site), studio/ (app/studio), site_meta.json, training-set.json
//   resources/upstream  the UI scripts, styles and language files the build reads (lib/inject.mjs, lib/patches.mjs)
// and deletes the clone. Needs git and about 2 GB free. Run `npm run prepare-game` afterwards.
//
// Usage: npm run sync-upstream                  the pinned release (REF below)
//        npm run sync-upstream -- v2.1.0        another tag or branch of the backup
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { UPSTREAM, WEB } from "./lib/paths.mjs";
import { UPSTREAM_FILES } from "./lib/ui-sources.mjs";
import { PATCH_SOURCE } from "./lib/patches.mjs";

const REPO = "https://github.com/mreshnaan/open-aim-backup";
// The backup holds one snapshot of open-aim on main (its v2.0.0 release files are attached as a release).
const REF = process.argv[2] || "main";
const SPARSE = [
  "/base/", "/app/site/", "/app/studio/", "/app/i18n/", "/site_meta.json", "/scenarios/",
  "/scripts/build-scenarios.mjs", "/LICENSE", "/app/*.js", "/app/*.cjs", "/app/*.css",
];

// core.longpaths: some cached API answers have file names longer than Windows allows by default.
const git = (cwd, ...args) => execFileSync("git", ["-c", "core.longpaths=true", ...args], { cwd, stdio: "inherit" });
const clone = fs.mkdtempSync(path.join(os.tmpdir(), "aimpro-upstream-"));

/** Moves a folder or file into place, replacing what was there. */
function replace(from, to) {
  fs.rmSync(to, { recursive: true, force: true });
  fs.mkdirSync(path.dirname(to), { recursive: true });
  try { fs.renameSync(from, to); } catch { fs.cpSync(from, to, { recursive: true }); } // rename fails across drives
}

try {
  console.log(`Downloading ${REPO} at ${REF} (only the folders AimPro uses)...`);
  git(clone, "clone", "--depth", "1", "--branch", REF, "--filter=blob:none", "--no-checkout", REPO, ".");
  git(clone, "sparse-checkout", "set", "--no-cone", ...SPARSE);
  git(clone, "checkout");

  // Upstream's own scenario builder writes app/training-set.json from scenarios/.
  execFileSync(process.execPath, [path.join(clone, "scripts", "build-scenarios.mjs")], { cwd: clone, stdio: "inherit" });

  const app = path.join(clone, "app");
  const needed = [...UPSTREAM_FILES, PATCH_SOURCE];
  const missing = needed.filter((f) => !fs.existsSync(path.join(app, f)));
  if (missing.length) throw new Error(`upstream ${REF} no longer has: ${missing.join(", ")}`);

  // HIDE_CSS lives inline in upstream's main.js; the build reads it from hide.css.
  const main = fs.readFileSync(path.join(app, "main.js"), "utf8");
  const hide = /^const HIDE_CSS = `\r?\n([\s\S]*?)^`;/m.exec(main);
  if (!hide) throw new Error("main.js changed: HIDE_CSS not found");

  const sources = path.join(clone, "aimpro-upstream");
  for (const file of needed) {
    fs.mkdirSync(path.dirname(path.join(sources, file)), { recursive: true });
    fs.copyFileSync(path.join(app, file), path.join(sources, file));
  }
  fs.writeFileSync(path.join(sources, "hide.css"), `/* Upstream HIDE_CSS (app/main.js): ad slots and author credit. */\n${hide[1]}`);
  fs.copyFileSync(path.join(clone, "LICENSE"), path.join(sources, "LICENSE"));
  fs.writeFileSync(path.join(sources, "VERSION"), `${REF}\n`);

  replace(sources, UPSTREAM);
  replace(path.join(clone, "base"), path.join(WEB, "base"));
  replace(path.join(app, "site"), path.join(WEB, "site"));
  replace(path.join(app, "studio"), path.join(WEB, "studio"));
  replace(path.join(clone, "site_meta.json"), path.join(WEB, "site_meta.json"));
  replace(path.join(app, "training-set.json"), path.join(WEB, "training-set.json"));
  console.log(`✔ resources/ updated to open-aim ${REF}. Next: npm run prepare-game`);
} finally {
  fs.rmSync(clone, { recursive: true, force: true, maxRetries: 5 });
}
