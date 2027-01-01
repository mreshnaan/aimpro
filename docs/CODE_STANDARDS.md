# AimPro code standards

How code in this repository is organised and written. Follow it for every change, and update this file when a
rule changes.

## 1. Project layout

| Folder | What lives there | Edited by hand? |
| --- | --- | --- |
| `resources/upstream/` | Exact copies of the upstream open-aim UI scripts, styles, language files and the JS modules the Rust code is ported from | **No.** Replaced by `npm run sync-upstream` |
| `resources/web/` | The game files (base, site, studio, training set). Git-ignored, about 2.4 GB | **No.** Replaced by `npm run sync-upstream` |
| `gen/` | Built from the two folders above by `npm run prepare-game`. Git-ignored | **No** |
| `scripts/` | Node build scripts: `sync-upstream.mjs`, `prepare-game.mjs` | Yes |
| `scripts/lib/` | One module per build job: paths, UI source list, injection, language packs, bundle patches, rebrand | Yes |
| `shell/` | AimPro's own page code: the desktop bridge, `brand-name.js`, `native-engine.js`, `native-watch.js`, `overrides.css` | Yes |
| `src-tauri/src/` | The Rust desktop app (see section 4) | Yes |
| `docs/` | Documentation, including this file | Yes |

**Golden rule: never edit upstream files.** Change upstream behaviour in one of these places instead:

- Which upstream scripts and styles are included → `scripts/lib/ui-sources.mjs`
- Text replaced in every injected file (the AimPro name) → `scripts/lib/brand.mjs`
- String patches to game bundles → `scripts/lib/patches.mjs`, with an anchor check
- Look and feel → `shell/overrides.css`, with a comment saying why
- AimPro-only page scripts → `shell/`, listed in `SHELL_SCRIPTS` in `scripts/lib/inject.mjs`

This keeps each upstream update to one command, with no merge work.

## 2. General rules (every language)

- **One job per file.** A file that needs "and" to describe it should be split.
- **Keep files short.** Aim for about 300 lines or fewer. Split by responsibility, not by line count (for
  example, `game/arenas.rs` was split out of `game/drill_plan.rs`).
- **Names say what a thing is or does.** Use whole words (`drill_tweaks`, not `dt`) and follow the surrounding
  file's style.
- **Comments explain why, not what.** Each file starts with a short header saying its job. Public items get a
  one-line doc comment. Mark upstream ports with their source (`port of upstream app/drill-plan.js`).
- **Smallest complete change.** No options, layers or "for later" code nobody asked for. Delete dead code instead
  of leaving it behind.
- **No duplicate code.** Before writing a helper, search for one (`util/`, `scripts/lib/`, the bridge). When the
  same logic appears a second time, move it into one shared function and call it from both places. For example,
  `util::fsx::write_bytes_atomic` serves both the JSON stores and the native engine download, and
  `util::json::str_field` replaces `.get(k).and_then(Value::as_str).unwrap_or("")`. Shared helpers live in
  `util/` (Rust), `scripts/lib/` (build) or `desktop-bridge.js` (page).
- **Tests live in a `tests/` folder beside the code they test**, never in the source file (see section 4).
- **Keep each file's line endings.** Some files use CRLF and some use LF; never convert a whole file.
- **No secrets, no personal data** in code, logs or commits.

## 3. SOLID, applied to this project

| Principle | What it means here |
| --- | --- |
| Single responsibility | One module per feature: `game/drill_tweaks.rs` only changes scenes, `server/lobby_api.rs` only speaks HTTP, `catalog.rs` only stores picks |
| Open/closed | Add a feature by adding an entry (a row in `UI_SCRIPTS`, a `SERVE_PATCHES` item, a route) rather than rewriting existing code |
| Liskov substitution | A replacement must accept the same inputs as what it replaces: the desktop bridge matches upstream's `preload.js` API, and ported Rust functions return what the upstream JavaScript returns |
| Interface segregation | Small, focused APIs: the page gets only the Tauri commands listed in `capabilities/game.json` |
| Dependency inversion | Game logic (`game/`) knows nothing about HTTP or Tauri; the server and commands call into it |

## 4. Rust (`src-tauri/src/`)

```
game/       drill logic with no I/O: enemy rank, shuffle, tweaks, Aim Rush room, drill plan, arenas
native/     the optional native engine: file list, download, install, engine process and its messages
skins/      custom skins for the native engine: folder checks (scan, features), GitHub catalog, downloads
server/     the local HTTP server: routing (api.rs), drill endpoints, lobby endpoints, static files
commands/   Tauri commands the page calls through the bridge
studio/     the player's Studio drills, runs and bot presets
util/       shared helpers: JSON (util/json.rs), files (util/fsx.rs), time
<module>/tests/   the tests of that module's files, one test file per source file
```

- `cargo clippy --all-targets -- -D warnings` must pass; no warnings are allowed.
- Validate everything that comes from the page or a file at the boundary. Writes from the page need the
  `X-Aim-Local: 1` header (`drills_api::is_local_write`). Never `unwrap()` input.
- Use the helpers in `util/json.rs` (`read_value`, `write_atomic`, `truthy`, `js_number`) so JSON files are
  written atomically and numbers look the way the game expects.
- **Ports of upstream JavaScript must give the same results as the original.** Copy its rounding, its defaults
  and its edge cases. If you leave something out on purpose, say so in a comment.
- **Tests:** new logic gets a small test. Tests go in `<module>/tests/<file>.rs` (for example
  `native/tests/manifest.rs` tests `native/manifest.rs`). The source file ends with:

  ```rust
  #[cfg(test)]
  #[path = "tests/manifest.rs"]
  mod tests;
  ```

  The test file starts with `use super::*;`, so it can test private functions. (This is a binary crate, so
  Cargo's top-level `tests/` folder could only reach public items of a library.) Tests that need the network
  are not committed.
- **A new Tauri command touches four places:** the `generate_handler!` list in `main.rs`, `COMMANDS` in `build.rs`,
  `capabilities/game.json` and `shell/desktop-bridge.js`.

## 5. Build scripts (`scripts/`)

- ES modules with `node:` imports (`import fs from "node:fs"`), and no npm dependencies for the build.
- Constants at the top of the file, exported functions at the bottom.
- Paths come from `scripts/lib/paths.mjs` only.
- Fail loudly when upstream changes shape (a patch anchor or a file goes missing) instead of writing broken output.

## 6. Page code (`shell/`)

- Reuse the game's own look: copy the classes and `data-v-*` scope attributes of the neighbouring upstream row
  (see `native-engine.js`) instead of writing new CSS.

- `desktop-bridge.js` runs only on the game's own origin and exposes frozen objects.
- Features AimPro doesn't have are left out of the bridge, so upstream scripts hide them (they check with
  `window.__aimDesktop?.feature`).
- Rust sends events to the page with `page::emit(window, channel, message)` (`window.__aimEmit`), not by adding
  globals; the bridge hands them to that channel's listeners.
- CSS overrides go in `overrides.css`, grouped under a comment naming the upstream script they change and why.

## 7. Updating from upstream

1. Copy the new open-aim release into github.com/mreshnaan/open-aim-backup first: its files on `main` and its
   release files under the same tag. AimPro downloads only from the backup. Then `npm run sync-upstream`
   (or `npm run sync-upstream -- <tag>`), then `npm run prepare-game`.
2. Read upstream's `app/main.js`, `app/preload.js` and the ported modules (`PORTED_FILES` in `ui-sources.mjs`) for
   changes, and port any that matter to Rust and the bridge.
3. Add or remove scripts in `ui-sources.mjs`. Each left-out script is listed with its reason.
4. Update the pinned `REF` in `sync-upstream.mjs` and the version in `package.json`, `src-tauri/tauri.conf.json`
   and `src-tauri/Cargo.toml` to match upstream.
5. Update `ENGINE_VERSION` in `src-tauri/src/native/install.rs` to the same release, and compare upstream's
   `app/native-round.js` with `native/engine.rs`, `events.rs` and `round.rs`. The engine and the page files must
   come from the same release.
6. Compare upstream's `app/custom-skins.js` and `app/skin-*.js` with `src-tauri/src/skins/`; the skin folder checks
   must match what that release's engine accepts.
7. If upstream's `LICENSE` changed, update the copy in `THIRD_PARTY_NOTICES.md`.

## 8. Before every commit

```
npm run prepare-game   # no "anchor missing" warnings
npm test               # Rust tests
npm run lint           # clippy, warnings are errors
```

Then start the app (`npm run dev`) and open the changed screen once.
