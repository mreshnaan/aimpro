//! Declares the app's own commands so the game window (served from http://localhost, a remote
//! origin for Tauri) can be granted exactly these, and nothing else, in capabilities/game.json.

/// Every command in `main.rs`'s `generate_handler!`; keep the two lists in step.
const COMMANDS: &[&str] = &[
    "app_quit",
    "app_restart",
    "set_fullscreen",
    "toggle_fullscreen",
    "set_display_mode",
    "open_external",
    "frame_log",
    "preparation_error",
    "page_log",
    "studio_list",
    "studio_get",
    "studio_save",
    "studio_remove",
    "studio_record",
    "studio_clear_recording",
    "studio_runs",
    "studio_save_run",
    "studio_rename_run",
    "studio_remove_run",
    "studio_bots",
    "studio_save_bot",
    "studio_rename_bot",
    "studio_remove_bot",
    "backups_list",
    "backups_create",
    "backups_restore",
    "backups_open",
    "backups_export",
    "backups_import",
    "hitsound_pick",
    "hitsound_read",
    "valorant_choose",
    "native_state",
    "native_warm",
    "native_load",
    "native_cmd",
    "native_prepare_skin",
    "native_install",
    "native_install_cancel",
    "native_uninstall",
    "native_watch",
    "skins_list",
    "skins_preview",
    "skins_change",
    "skins_cancel",
];

fn main() {
    let manifest = tauri_build::AppManifest::new().commands(COMMANDS);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest)).expect("tauri build step failed");
}
