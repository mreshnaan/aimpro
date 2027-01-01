# AimPro

An offline aim trainer: the open-aim web game (upstream github.com/unkwsr/open-aim; AimPro downloads from its copy,
github.com/mreshnaan/open-aim-backup) running in a Tauri
(Rust + WebView2) desktop shell instead of Electron.

**Follow [docs/CODE_STANDARDS.md](docs/CODE_STANDARDS.md) for every change:** folder layout, file size, naming,
SOLID, the Rust, build script and page code rules, the upstream update steps and the pre-commit checks.

Key rule: never edit `resources/upstream/`, `resources/web/` or `gen/`. They are replaced by
`npm run sync-upstream` and `npm run prepare-game`.
