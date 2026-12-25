//! The menu bar menu and the Settings window, plus the argument parser of `nitfixctl`.

pub mod apps;
pub mod ctl;
pub mod hotkey;
pub mod tray;
pub mod ui;

include!(concat!(env!("OUT_DIR"), "/verified.rs"));

/// Whether the repository holds evidence that this feature works in the running app.
pub fn is_verified(slug: &str) -> bool {
    VERIFIED.binary_search(&slug).is_ok()
}
