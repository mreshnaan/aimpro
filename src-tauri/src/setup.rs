//! Startup, in order: find the game files, bring over Electron data (first start only), apply a
//! scheduled backup restore and back up, start the local server, then open the window.

use crate::paths::{find_root, Paths};
use crate::server::files::Injections;
use crate::settings::pick_port;
use crate::state::{AppState, SharedState};
use crate::{migrate, server, window};
use std::sync::Arc;
use tauri::{App, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

fn fail(app: &App, message: String) {
    log::error!("{message}");
    let handle = app.handle().clone();
    app.dialog().message(message).title("AimPro").kind(MessageDialogKind::Error).show(move |_| handle.exit(1));
}

pub fn run(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    let Some(root) = find_root() else {
        fail(app, "The game files are missing. Put the \"resources\" and \"gen\" folders next to the app \
            (run `npm run prepare-game` to create gen), or set AIM_ROOT to the folder that holds them.".into());
        return Ok(());
    };
    let user_data = app.path().app_data_dir()?;
    let app_data_parent = user_data.parent().map_or_else(|| user_data.clone(), ToOwned::to_owned);
    std::fs::create_dir_all(&user_data)?;
    let local_data = app.path().app_local_data_dir()?;
    let paths = Paths::new(&root, user_data, &app_data_parent, &local_data);

    migrate::import_electron_data(&paths, &app_data_parent);
    let mut state = AppState::new(paths, pick_port());
    state.backups.on_startup();
    // A restore may have brought back shell-settings.json.
    if let Ok(settings) = state.settings.get_mut() {
        *settings = state.settings_file.load();
    }
    state.inject = Injections::load(&state.paths.inject);
    let state: SharedState = Arc::new(state);

    if let Err(error) = tauri::async_runtime::block_on(server::start(state.clone())) {
        let port = state.port;
        fail(app, if error.kind() == std::io::ErrorKind::AddrInUse {
            format!("Port {port} is already in use by another program (for example the Electron openVaim).\n\n\
                Close it and start AimPro again, or start it with --port=<number>. \
                Settings and history are saved per port.")
        } else {
            format!("Could not start the local game server on port {port}:\n{error}")
        });
        return Ok(());
    }
    log::info!("serving {} from {}", state.origin(), root.display());
    let skins = state.clone();
    tauri::async_runtime::spawn(async move { skins.skins.startup().await });
    window::open(app.handle(), &state)?;
    app.manage(state);
    Ok(())
}
