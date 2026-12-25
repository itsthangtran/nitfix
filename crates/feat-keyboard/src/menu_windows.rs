//! Opens and closes the windows of the Passwords, Weather and Now Playing menu bar items.

use crate::{
    elements::{self, MENU_BAR_AGENT},
    util::{self, Request},
};
use anyhow::{Result, bail};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output};
use nitfix_platform::{Rect, apps, windows};
use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

/// The first is the item with artwork that appears while something plays.
const NOW_PLAYING: [&str; 2] = ["live-activity-pill-com.apple.MediaRemoteUIService", "com.apple.menuextra.now-playing"];

/// How long a window that the question of Shortcuts closed still counts as open.
const REMEMBERED: Duration = Duration::from_secs(60);

/// What became of the window that Nitfix opened last.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Last {
    #[default]
    Unknown,
    Open,
    ClosedByQuestion(Instant),
}

impl Last {
    fn closed(asking: bool, now: Instant) -> Self {
        if asking { Self::ClosedByQuestion(now) } else { Self::Unknown }
    }

    /// Whether a person who runs a shortcut takes the window for open. The question of Shortcuts takes the focus, which
    /// closes the window before the action arrives. A window last seen open closed just now, for the same reason.
    fn counts_as_open(self, open: bool, asking: bool, now: Instant) -> bool {
        open || asking
            && match self {
                Self::Unknown => false,
                Self::Open => true,
                Self::ClosedByQuestion(at) => now.duration_since(at) < REMEMBERED,
            }
    }
}

/// Counts the windows opened so far, so that only the watcher of the newest one writes.
type Memory = Arc<Mutex<(u64, Last)>>;

fn lock(memory: &Memory) -> MutexGuard<'_, (u64, Last)> {
    memory.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Follows a window that was just opened until it closes.
fn watch(memory: &Memory, turn: u64, pid: i32, item: Rect) {
    const LONGEST: Duration = Duration::from_secs(600);
    let is_open = || elements::popover(&windows::on_screen(), pid, item);
    let mut last = Last::Unknown;
    if elements::wait(Duration::from_secs(3), || is_open().then_some(())).is_some() {
        lock(memory).1 = Last::Open;
        let end = Instant::now() + LONGEST;
        while is_open() {
            if Instant::now() > end || lock(memory).0 != turn {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        last = Last::closed(apps::shortcuts_question_in_front(), Instant::now());
    }
    let mut memory = lock(memory);
    if memory.0 == turn {
        memory.1 = last;
    }
}

pub struct MenuWindow {
    kind: Kind,
    memory: Memory,
}

#[derive(Clone, Copy)]
enum Kind {
    Passwords,
    Weather,
    NowPlaying,
}

impl MenuWindow {
    pub fn all() -> [Self; 3] {
        [Kind::Passwords, Kind::Weather, Kind::NowPlaying].map(|kind| Self { kind, memory: Memory::default() })
    }
}

impl Feature for MenuWindow {
    fn id(&self) -> FeatureId {
        match self.kind {
            Kind::Passwords => FeatureId::TogglePasswordsWindow,
            Kind::Weather => FeatureId::ToggleWeatherWindow,
            Kind::NowPlaying => FeatureId::ToggleNowPlayingWindow,
        }
    }

    fn run(&mut self, invocation: &Invocation, _: &dyn Host) -> Result<Output> {
        let (bundle, identifiers, missing): (_, &[&str], _) = match self.kind {
            Kind::Passwords => (
                "com.apple.Passwords.MenuBarExtra",
                &[],
                "Turn on “Show Passwords in Menu Bar” in the settings of the Passwords app first",
            ),
            Kind::Weather => ("com.apple.weather.menu", &[], "Turn on Weather in System Settings > Menu Bar first"),
            Kind::NowPlaying => {
                (MENU_BAR_AGENT, &NOW_PLAYING, "Now Playing is not in the menu bar. It appears while something plays")
            }
        };
        let Ok((pid, item)) = elements::menu_bar_item(bundle, identifiers) else { bail!(missing) };
        let open = elements::has_popover(pid, &item)?;
        let asking = apps::shortcuts_question_in_front();
        let mut memory = lock(&self.memory);
        let seems_open = memory.1.counts_as_open(open, asking, Instant::now());
        let Request::Set(wanted) = util::request(invocation, seems_open)? else { return Ok(util::on_off(open)) };
        // Every toggle uses up the note, and stops an older watcher.
        *memory = (memory.0 + 1, Last::Unknown);
        let turn = memory.0;
        if wanted != open {
            let memory = self.memory.clone();
            util::background("menu-window", move || {
                apps::wait_for_shortcuts_question(Duration::from_secs(5));
                // The end of the question may have closed the window already.
                if elements::has_popover(pid, &item)? != wanted {
                    elements::press(&item)?;
                }
                if wanted {
                    watch(&memory, turn, pid, item.frame()?);
                }
                Ok(())
            })?;
        }
        Ok(util::on_off(wanted))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_closed_by_the_question_counts_as_open_for_a_minute() {
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let closed = Last::closed(true, start);
        assert!(closed.counts_as_open(false, true, after(1)));
        assert!(closed.counts_as_open(false, true, after(59)));
        assert!(!closed.counts_as_open(false, true, after(60)));
        // A hotkey or the menu goes by what is on the screen.
        assert!(!closed.counts_as_open(false, false, after(1)));
    }

    #[test]
    fn a_window_that_the_person_closed_does_not_count_as_open() {
        let now = Instant::now();
        assert!(!Last::closed(false, now).counts_as_open(false, true, now));
        assert!(!Last::Unknown.counts_as_open(false, true, now));
        assert!(Last::Unknown.counts_as_open(true, false, now));
    }

    #[test]
    fn a_window_that_closed_before_the_watcher_noticed_counts_as_open() {
        let now = Instant::now();
        assert!(Last::Open.counts_as_open(false, true, now));
        assert!(!Last::Open.counts_as_open(false, false, now));
    }
}
