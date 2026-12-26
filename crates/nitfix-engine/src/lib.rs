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

pub use handle::{Engine, EngineHandle, StartError, is_first_run};
pub use nitfix_features::features;
