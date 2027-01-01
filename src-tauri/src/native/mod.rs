//! The optional native engine: upstream's aimval-engine.exe plays rounds instead of the web 3D engine
//! (Settings > Video > 3D engine). Downloaded on request from upstream's release; the web engine stays
//! the default and needs nothing from here.

mod download;
mod engine;
mod events;
mod install;
mod manifest;
pub mod round;
mod runs;

pub use engine::Engine;
pub use events::emit;
pub use install::{Install, ENGINE_VERSION};
use std::path::PathBuf;
use std::sync::Arc;

pub struct Native {
    pub install: Install,
    pub engine: Arc<Engine>,
}

impl Native {
    /// `dir`: the engine's folder (local app data), `web`: resources/web, `user_data`: runs and engine logs.
    pub fn new(dir: PathBuf, web: PathBuf, user_data: &std::path::Path) -> Self {
        Self { engine: Arc::new(Engine::new(dir.clone(), web, user_data)), install: Install::new(dir) }
    }
}
