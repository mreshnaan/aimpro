// Shared paths for the build-time scripts. The game checkout lives in ./game (never edited);
// everything generated from it goes to ./gen, which the Rust server reads at runtime.
import path from "node:path";
import { fileURLToPath } from "node:url";

export const PROJECT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
export const GAME = path.join(PROJECT, "game");
export const GAME_APP = path.join(GAME, "app");
export const GAME_SITE = path.join(GAME_APP, "site");
export const GAME_BASE = path.join(GAME, "base");
export const SHELL = path.join(PROJECT, "shell");
export const GEN = path.join(PROJECT, "gen");
export const GEN_OVERLAY = path.join(GEN, "overlay");
export const GEN_INJECT = path.join(GEN, "inject");
export const GEN_LANG = path.join(GEN, "lang");

/** Converts a file path inside `root` to the URL path the server answers it on. */
export function urlPathOf(root, file) {
  return "/" + path.relative(root, file).split(path.sep).join("/");
}
