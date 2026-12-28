//! Runs pyprocgame (P-ROC) games in Visual Pinball X, in an embedded Python 3.
pub mod api;
pub mod audio;
pub mod host;
pub mod mech;
mod page;
pub mod pinproc;
pub mod plugin;
pub mod py2;
pub mod python;
pub mod surface;

/// Levels of the log of VPX.
#[derive(Clone, Copy)]
pub enum Level {
    Debug = 0,
    Info = 1,
    Warning = 2,
    Error = 3,
}

pub fn log(level: Level, message: &str) {
    plugin::write_log(level, message);
}
pub mod view;
