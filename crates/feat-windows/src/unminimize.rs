//! Restores the windows of an app that becomes active while all of them are minimized.

use crate::common::{FINDER, background, open_windows};
use anyhow::Result;
use nitfix_core::{Feature, FeatureId, Host, Signal};
use nitfix_platform::{ax::Element, log, spaces};
use std::time::{Duration, Instant};

const ID: FeatureId = FeatureId::UnminimizeOnActivate;
/// Finder comes forward by itself right before or after another app goes away.
const FALLBACK: Duration = Duration::from_millis(400);
/// Lets the Dock finish when a click on it already restores a window.
const SETTLE: Duration = Duration::from_millis(150);

#[derive(Default)]
pub struct UnminimizeOnActivate {
    /// When an app last quit or hid.
    gone: Option<Instant>,
    waiting: Option<i32>,
}

impl Feature for UnminimizeOnActivate {
    fn id(&self) -> FeatureId {
        ID
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        match signal {
            Signal::AppHidden { .. } | Signal::AppTerminated { .. } => {
                self.gone = Some(Instant::now());
                self.waiting = None;
            }
            Signal::AppActivated { bundle, pid } if bundle == FINDER => {
                let fallback = self.gone.is_some_and(|at| at.elapsed() < FALLBACK);
                self.waiting = (!fallback).then_some(*pid);
                if !fallback {
                    host.wake_after(ID, FALLBACK, 0);
                }
            }
            Signal::AppActivated { pid, .. } => {
                self.waiting = None;
                restore(*pid);
            }
            Signal::Timer { .. } => {
                if let Some(pid) = self.waiting.take() {
                    restore(pid);
                }
            }
            _ => {}
        }
        Ok(())
    }
}

fn restore(pid: i32) {
    background(ID, move || {
        std::thread::sleep(SETTLE);
        let listed = Element::app(pid).windows()?;
        let minimized: Vec<_> =
            listed.iter().filter(|window| window.flag("AXMinimized").unwrap_or(false)).collect();
        let ids: Vec<u32> = minimized.iter().filter_map(|window| window.window_id().ok()).collect();
        // Looks at other Spaces and fullscreen too, which accessibility leaves out.
        if minimized.is_empty() || open_windows(pid, Some(&listed)).iter().any(|id| !ids.contains(id)) {
            return Ok(());
        }
        let current = spaces::current().unwrap_or_default();
        for window in minimized {
            let spaces = window.window_id().ok().and_then(|id| spaces::of_window(id).ok()).unwrap_or_default();
            // Some apps refuse, for example while a sheet is open. The others still follow.
            if is_here(&spaces, &current)
                && let Err(error) = window.set_flag("AXMinimized", false)
            {
                log::info(format_args!("a window did not come back: {error}"));
            }
        }
        Ok(())
    });
}

/// Restoring a window of another Space would take the user there. Unknown Spaces count as here.
fn is_here(spaces: &[u64], current: &[u64]) -> bool {
    current.is_empty() || spaces.is_empty() || spaces.iter().any(|space| current.contains(space))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_of_other_spaces_stay_minimized() {
        assert!(is_here(&[1], &[1, 9]));
        assert!(!is_here(&[7], &[1, 9]));
        assert!(is_here(&[], &[1]) && is_here(&[7], &[]), "macOS did not tell");
    }
}
