// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backups;
mod catalog;
mod commands;
mod display;
mod error;
mod game;
mod migrate;
mod native;
mod page;
mod paths;
mod server;
mod settings;
mod setup;
mod skins;
mod state;
mod studio;
mod util;
mod window;

use commands::{backups as bk, media, native as nt, shell, skins as sk, studio as st};
use tauri::Manager;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    tauri::Builder::default()
        // A second launch focuses the running game instead of starting another server.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            shell::app_quit, shell::app_restart, shell::set_fullscreen, shell::toggle_fullscreen,
            shell::set_display_mode, shell::open_external, shell::frame_log, shell::preparation_error, shell::page_log,
            st::studio_list, st::studio_get, st::studio_save, st::studio_remove, st::studio_record,
            st::studio_clear_recording, st::studio_runs, st::studio_save_run, st::studio_rename_run,
            st::studio_remove_run, st::studio_bots, st::studio_save_bot, st::studio_rename_bot, st::studio_remove_bot,
            bk::backups_list, bk::backups_create, bk::backups_restore, bk::backups_open, bk::backups_export,
            bk::backups_import,
            media::hitsound_pick, media::hitsound_read, media::valorant_choose,
            nt::native_state, nt::native_warm, nt::native_load, nt::native_cmd, nt::native_prepare_skin,
            nt::native_install, nt::native_install_cancel, nt::native_uninstall, nt::native_watch,
            sk::skins_list, sk::skins_preview, sk::skins_change, sk::skins_cancel,
        ])
        .setup(|app| setup::run(app))
        .build(tauri::generate_context!())
        .expect("error while building AimPro")
        .run(|app, event| {
            // A running native engine is closed with the app (it would otherwise outlive it).
            if let tauri::RunEvent::Exit = event {
                if let Some(state) = app.try_state::<state::SharedState>() {
                    state.native.engine.shutdown_blocking();
                }
            }
        });
}
