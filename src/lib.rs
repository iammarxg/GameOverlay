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

/// The app has no final name yet, so it is written in one place.
pub const NAME: &str = "GameOverlay";
