// Records upstream's enemy-rank and drill-shuffle results for every bundled drill, so the Rust
// port can be checked against the original JavaScript (`cargo test` reads gen/parity.json).
// Run after `npm run prepare-game`: `npm run parity`.
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { GEN, TRAINING_SET, UPSTREAM } from "./lib/paths.mjs";

const require = createRequire(import.meta.url);
const enemyRank = require(path.join(UPSTREAM, "enemy-rank.js"));
const drillShuffle = require(path.join(UPSTREAM, "drill-shuffle.js"));
const set = JSON.parse(fs.readFileSync(TRAINING_SET, "utf8"));

const typeOf = (code) => (set.items.find((i) => i.shareCode === code) || {}).type;
// A fixed generator stands in for Math.random, so the "who crouches" pick is reproducible too.
const fixedRandom = () => { let x = 0.137; return () => (x = (x * 9301 + 0.49297) % 1); };

const cases = Object.entries(set.scenes).map(([code, scene]) => {
  const type = typeOf(code);
  const hold = enemyRank.isHoldSite(scene, type);
  const ranks = {};
  for (const id of enemyRank.IDS) {
    ranks[id] = { info: enemyRank.info(scene, id), scene: enemyRank.sceneWithRank(scene, id, hold, false) };
  }
  return {
    code, type: type ?? null, scene, hold, healFrom: enemyRank.healFrom(scene, type),
    info: enemyRank.info(scene), ranks,
    shuffled: drillShuffle.shuffleScene(scene, fixedRandom(), code),
  };
});

fs.mkdirSync(GEN, { recursive: true });
fs.writeFileSync(path.join(GEN, "parity.json"), JSON.stringify({ cases }));
console.log(`✔ ${cases.length} drills recorded to gen/parity.json`);
