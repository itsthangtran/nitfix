//! The Settings window. Everything here works from [`State`] alone, so it renders headless.

mod inspector;
pub mod names;
pub mod options;
mod pages;
pub mod search;
mod state;
mod view;

pub use state::{Command, Finding, FoundApp, Page, Slot, State};
pub use view::view;

/// Default window size in points.
pub const WINDOW: (f32, f32) = (860.0, 640.0);

/// Sans and mono families: the system font, with Rune's built-in Inter behind it.
pub const FONTS: (&str, &str) = ("System Font, Inter", "ui-monospace");
