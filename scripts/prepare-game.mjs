// Build step, run after changing anything in resources/ or shell/: `npm run prepare-game`.
// 1. Writes the patched game bundles to gen/overlay (see lib/patches.mjs).
// 2. Writes the page injections and language packs to gen/ (see lib/inject.mjs).
// Node is only needed here; the desktop app itself runs without it.
import fs from "node:fs";
import { GEN, TRAINING_SET, WEB_BASE } from "./lib/paths.mjs";
import { buildOverlay } from "./lib/patches.mjs";
import { buildInjections } from "./lib/inject.mjs";

function step(label, run) {
  const started = Date.now();
  const result = run();
  console.log(`✔ ${label} (${Date.now() - started} ms)`);
  return result;
}

if (!fs.existsSync(WEB_BASE) || !fs.existsSync(TRAINING_SET)) {
  console.error("Game files not found in resources/web (base/, site/, studio/, training-set.json).");
  process.exit(1);
}

fs.rmSync(GEN, { recursive: true, force: true });
const patched = step("patched bundles", buildOverlay);
console.log(`  ${patched.length} files: ${patched.join(", ")}`);
step("page injections and language packs", buildInjections);
