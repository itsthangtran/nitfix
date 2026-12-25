//! Owns every feature on one thread and routes signals, input and IPC to them.

pub mod client;
mod gate;
mod handle;
mod host;
mod router;
mod runtime;
mod server;
mod store;
mod system;
#[cfg(test)]
mod tests;

pub use handle::{Engine, EngineHandle, StartError};

use nitfix_core::Feature;

/// Every feature in the build, in no particular order.
pub fn features() -> Vec<Box<dyn Feature>> {
    [
        feat_finder::features,
        feat_files::features,
        feat_windows::features,
        feat_keyboard::features,
        feat_media::features,
        feat_system::features,
    ]
    .into_iter()
    .flat_map(|features| features())
    .collect()
}
