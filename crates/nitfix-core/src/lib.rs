//! Pure domain types. No Apple APIs, no I/O.

pub mod catalog;
pub mod feature;
pub mod input;
pub mod ipc;
pub mod message;
pub mod settings;

pub use catalog::{CATALOG, Descriptor, FeatureId, Group, Kind, Lane, Permission};
pub use feature::{Feature, Host, Output, Signal};
pub use input::{Input, InputFilter, Key, KeyEvent, Mods, MouseButton, Synth, Verdict};
