//! The parts shared by the overlay and its settings window.
pub mod canvas;
pub mod cards;
pub mod config;
pub mod layout;
pub mod live;
pub mod logo;
pub mod look;
pub mod reading;
pub mod stats;
pub mod ui;
#[cfg(windows)]
pub mod win;

/// What people see everywhere in the app.
pub const NAME: &str = "Misfire";
