//! The Nitfix window. Everything here works from [`State`] alone, so it renders headless.

mod first_run;
mod names;
mod options;
mod settings;
mod state;
mod view;

pub use state::{Command, Screen, Slot, State};
pub use view::view;

/// Default window size in points.
pub const WINDOW: (f32, f32) = (560.0, 640.0);

/// Sans and mono families: the system font, with Rune's built-in Inter behind it.
pub const FONTS: (&str, &str) = ("System Font, Inter", "ui-monospace");
