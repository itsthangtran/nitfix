//! Restores minimized windows when their app becomes active.

use crate::{
    common::{FINDER, Options, background, choice},
    desktop,
};
use anyhow::Result;
use nitfix_core::{Feature, FeatureId, Host, Signal, settings::OptionSpec};
use nitfix_platform::spaces;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    All,
    AllIfNoneOpen,
    OneIfNoneOpen,
}

impl Mode {
    fn parse(text: &str) -> Self {
        match text {
            "all" => Self::All,
            "one-if-all-minimized" => Self::OneIfNoneOpen,
            _ => Self::AllIfNoneOpen,
        }
    }

    /// How many of the minimized windows to restore.
    fn count(self, open: usize, minimized: usize) -> usize {
        match self {
            Self::All => minimized,
            _ if open > 0 => 0,
            Self::AllIfNoneOpen => minimized,
            Self::OneIfNoneOpen => minimized.min(1),
        }
    }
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
                restore(*pid, Mode::parse(Options::load(host, ID).text("mode", "")));
            }
            Signal::Timer { .. } => {
                if let Some(pid) = self.waiting.take() {
                    restore(pid, Mode::parse(Options::load(host, ID).text("mode", "")));
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        let choices = [
            ("all", "All minimized windows"),
            ("all-if-all-minimized", "All windows, only if all are minimized"),
            ("one-if-all-minimized", "One window, only if all are minimized"),
        ];
        vec![choice("mode", "Restore", "all-if-all-minimized", &choices)]
    }
}

fn restore(pid: i32, mode: Mode) {
    background(ID, move || {
        std::thread::sleep(SETTLE);
        let minimized = desktop::minimized_windows(pid);
        if minimized.is_empty() {
            return Ok(());
        }
        // Counts windows on other Spaces and in fullscreen too, which accessibility leaves out.
        let open = desktop::real_windows(pid).len().saturating_sub(minimized.len());
        // Restoring a window of another Space would take the user there.
        let current = desktop::current_spaces();
        let here: Vec<_> = minimized
            .into_iter()
            .filter(|window| {
                let spaces = window.window_id().ok().and_then(|id| spaces::of_window(id).ok()).unwrap_or_default();
                current.is_empty() || spaces.is_empty() || spaces.iter().any(|space| current.contains(space))
            })
            .collect();
        desktop::set_minimized(&here[..mode.count(open, here.len())], false);
        Ok(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_restore_the_right_number_of_windows() {
        assert_eq!(Mode::parse("all").count(2, 3), 3);
        assert_eq!(Mode::parse("").count(1, 3), 0);
        assert_eq!(Mode::parse("all-if-all-minimized").count(0, 3), 3);
        assert_eq!(Mode::parse("one-if-all-minimized").count(0, 3), 1);
        assert_eq!(Mode::parse("one-if-all-minimized").count(1, 3), 0);
    }
}
