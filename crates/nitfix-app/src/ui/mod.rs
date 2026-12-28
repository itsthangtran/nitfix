//! What the menu and the windows show, without drawing it. Swift in `apple/UI` draws a [`Model`]
//! and answers with [`Event`]s.

mod menu;
mod model;
mod names;
mod state;

pub use menu::questions;
pub use model::{Model, ScreenName};
pub use state::{Command, Event, State};
