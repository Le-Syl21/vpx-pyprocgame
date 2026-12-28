//! What the plugin and the program of the game share: the state of the machine, and how they talk.
pub mod api;
pub mod files;
pub mod host;
pub mod mech;
pub mod wire;

use std::sync::OnceLock;

/// Levels of the log of VPX.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Debug = 0,
    Info = 1,
    Warning = 2,
    Error = 3,
}

impl From<u8> for Level {
    fn from(n: u8) -> Self {
        [Self::Debug, Self::Info, Self::Warning, Self::Error][n.min(3) as usize]
    }
}

static LOG: OnceLock<fn(Level, &str)> = OnceLock::new();

/// Where `log` writes: the log of VPX for the plugin, the plugin for a game.
pub fn log_to(write: fn(Level, &str)) {
    let _ = LOG.set(write);
}

pub fn log(level: Level, message: &str) {
    match LOG.get() {
        Some(write) => write(level, message),
        None => eprintln!("{message}"),
    }
}
