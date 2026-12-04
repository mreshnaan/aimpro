// One-time (and after every game update) build step: `npm run prepare-game`.
// 1. Builds the bundled drill list (game/app/training-set.json) with upstream's own script.
// 2. Writes the patched game bundles to gen/overlay (see lib/patches.mjs).
// 3. Writes the page injections and language packs to gen/ (see lib/inject.mjs).
// Node is only needed here; the desktop app itself runs without it.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { GAME, GAME_BASE, GEN } from "./lib/paths.mjs";
import { buildOverlay } from "./lib/patches.mjs";
import { buildInjections } from "./lib/inject.mjs";

function step(label, run) {
  const started = Date.now();
  const result = run();
  console.log(`✔ ${label} (${Date.now() - started} ms)`);
  return result;
}

if (!fs.existsSync(GAME_BASE)) {
  console.error(`Game files not found in ${GAME}. Clone https://github.com/unkwsr/open-aim there first.`);
  process.exit(1);
}

fs.rmSync(GEN, { recursive: true, force: true });
step("training set", () =>
  execFileSync(process.execPath, [path.join(GAME, "scripts", "build-scenarios.mjs")], { cwd: GAME, stdio: "inherit" }));
const patched = step("patched bundles", buildOverlay);
console.log(`  ${patched.length} files: ${patched.join(", ")}`);
step("page injections and language packs", buildInjections);
