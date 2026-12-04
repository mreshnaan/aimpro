// Shared paths for the build-time scripts.
// resources/web       the game files the app serves (maps, models, sounds, pages); not edited
// resources/upstream  upstream source files the build reads (UI scripts, styles, patch source)
// gen/                everything generated from them; the Rust server reads it at runtime
import path from "node:path";
import { fileURLToPath } from "node:url";

export const PROJECT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
export const WEB = path.join(PROJECT, "resources", "web");
export const WEB_BASE = path.join(WEB, "base");
export const WEB_SITE = path.join(WEB, "site");
export const WEB_STUDIO = path.join(WEB, "studio");
export const TRAINING_SET = path.join(WEB, "training-set.json");
export const UPSTREAM = path.join(PROJECT, "resources", "upstream");
export const SHELL = path.join(PROJECT, "shell");
export const GEN = path.join(PROJECT, "gen");
export const GEN_OVERLAY = path.join(GEN, "overlay");
export const GEN_INJECT = path.join(GEN, "inject");
export const GEN_LANG = path.join(GEN, "lang");

/** Converts a file path inside `root` to the URL path the server answers it on. */
export function urlPathOf(root, file) {
  return "/" + path.relative(root, file).split(path.sep).join("/");
}
