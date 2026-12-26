use anyhow::Result;
use nitfix_core::FeatureId;
use nitfix_platform::{log, spaces};

pub const FINDER: &str = "com.apple.finder";

/// Runs work that waits for other apps on its own thread.
pub fn background(id: FeatureId, work: impl FnOnce() -> Result<()> + Send + 'static) {
    let started = std::thread::Builder::new().name(id.slug().into()).spawn(move || {
        if let Err(error) = work() {
            log::error(format_args!("{}: {error:#}", id.slug()));
        }
    });
    if let Err(error) = started {
        log::error(format_args!("{}: {error}", id.slug()));
    }
}

/// The Spaces that are on a display now. Empty if macOS does not tell.
pub fn current_spaces() -> Vec<u64> {
    spaces::displays().unwrap_or_default().iter().map(|display| display.current).collect()
}
