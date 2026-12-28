//! The program that runs a pyprocgame (P-ROC) game, in an embedded Python 3, for the plugin of Visual Pinball X.
//!
//! A game is a program that somebody else wrote: it could do anything its user can do. So it does not run in VPX but
//! here, and this program gives up its rights before the game starts (cage.rs): it reads the folders of the game and of
//! the plugin, asks the plugin to write its files, and has neither the network nor other programs.
pub mod audio;
pub mod cage;
pub mod files;
pub mod guard;
pub mod out;
pub mod pinproc;
pub mod py2;
pub mod python;
pub mod surface;

pub use common::{Level, host, log};
