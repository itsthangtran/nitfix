//! The only crate that calls Apple APIs or uses `unsafe`.
//!
//! One module per capability, all callable from the engine thread. Anything that must touch
//! AppKit on the main thread hops there itself through [`main_thread`].

pub mod accessibility_display;
pub mod ai;
pub mod app_lookup;
pub mod appearance;
pub mod apps;
pub mod audio;
pub mod ax;
pub mod browser;
mod cf;
pub mod color;
pub mod color_panel;
pub mod cursor;
pub mod defaults;
pub mod disk_image;
pub mod display;
pub mod dock;
pub mod eject;
pub mod file_meta;
pub mod finder;
pub mod finder_events;
pub mod finder_extension;
pub mod function_keys;
pub mod hid;
pub mod hotkeys;
pub mod keymap;
pub mod log;
pub mod main_thread;
pub mod media_remote;
pub mod mission_control;
pub mod multitouch;
pub mod night_shift;
pub mod ocr;
pub mod overlay;
pub mod panels;
pub mod pasteboard;
pub mod paths;
pub mod peer;
pub mod permissions;
pub mod power;
mod private;
pub mod process;
pub mod recent_items;
pub mod result_panel;
pub mod screens;
pub mod screenshot_panel;
pub mod services;
pub mod sharing;
pub mod shield;
pub mod shortcuts_app;
pub mod signals;
pub mod sounds;
pub mod spaces;
pub mod spotlight_meta;
pub mod stand_in;
pub mod symbolic_hotkeys;
pub mod synth;
pub mod system_panes;
pub mod system_strings;
pub mod tap;
pub mod tcc;
pub mod text_selection;
pub mod vision;
pub mod volume_step;
pub mod windows;

use serde::{Deserialize, Serialize};

/// Global coordinates, top-left origin, in points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn contains(&self, (x, y): (f64, f64)) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.width && y < self.y + self.height
    }

    pub fn center(&self) -> (f64, f64) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }
}
