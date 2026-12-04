//! The Creator's local storage: drills, the copycat recording, runs and bot presets.

pub mod drills;
pub mod library;

use drills::{DrillStore, Entry};
use library::Library;
use std::path::Path;

pub struct Studio {
    pub drills: DrillStore,
    pub runs: Library,
    pub bots: Library,
}

impl Studio {
    pub fn new(user_data: &Path) -> Self {
        Self { drills: DrillStore::new(user_data), runs: Library::runs(user_data), bots: Library::bots(user_data) }
    }

    /// Drills the lobby lists as the player's own: the recording scene (while recording) first,
    /// then every saved drill, newest first.
    pub fn own_entries(&self) -> Vec<Entry> {
        self.drills.recording().into_iter().chain(self.drills.all()).collect()
    }
}
