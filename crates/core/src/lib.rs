//! Everything the shell decides without asking Windows. All of it is unit-tested.
pub mod agents;
pub mod bubble;
pub mod calc;
pub mod codes;
pub mod config;
pub mod date;
pub mod edit;
pub mod feeds;
pub mod i18n;
pub mod ics;
pub mod jumps;
pub mod layout;
pub mod looks;
pub mod lyrics;
pub mod ours;
pub mod phone;
pub mod quickadd;
pub mod release;
pub mod removal;
pub mod search;
pub mod songs;
pub mod stash;
pub mod store;
pub mod tasks;
pub mod toast;
pub mod tray_menu;
pub mod usage;
pub mod week;

pub use smooth_shapes::{color, geom, rect, Rect};

/// The one place the product name lives.
pub const APP: &str = "Sled";
/// The program this is a fork of. Its texts name it, and `tr` puts our name in its place.
pub const ORIGIN: &str = "Smooth";
