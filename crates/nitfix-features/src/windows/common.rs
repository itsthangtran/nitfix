use anyhow::Result;
use nitfix_core::FeatureId;
use nitfix_platform::{ax::Element, log, spaces, windows};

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

/// `listed` tells whether accessibility knows the window, which it only does for current Spaces.
fn is_open(on_screen: bool, spaces: &[u64], current: &[u64], listed: bool) -> bool {
    !spaces.is_empty() && (on_screen || listed || !spaces.iter().any(|space| current.contains(space)))
}

/// Windows on any Space, also minimized and hidden ones. Leaves out invisible helper windows and
/// closed windows that their app keeps for later.
pub fn open_windows(pid: i32, listed: Option<&[Element]>) -> Vec<u32> {
    let current = spaces::current().unwrap_or_default();
    // Without an answer every window counts, because callers act on apps that have none.
    let known: Option<Vec<u32>> = listed.map(|all| all.iter().filter_map(|window| window.window_id().ok()).collect());
    windows::all()
        .iter()
        .filter(|window| {
            window.pid == pid && window.layer == 0 && window.bounds.width >= 50.0 && window.bounds.height >= 50.0
        })
        .filter(|window| {
            let spaces = spaces::of_window(window.id).unwrap_or_default();
            let listed = known.as_ref().is_none_or(|known| known.contains(&window.id));
            is_open(window.on_screen, &spaces, &current, listed)
        })
        .map(|window| window.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closed_window_that_its_app_keeps_is_not_open() {
        assert!(is_open(true, &[1], &[1], false));
        assert!(is_open(false, &[1], &[1], true), "minimized or hidden");
        assert!(is_open(false, &[7], &[1], false), "on another Space");
        assert!(!is_open(false, &[1], &[1], false), "closed and kept");
        assert!(!is_open(false, &[], &[1], true), "a helper window");
    }
}
