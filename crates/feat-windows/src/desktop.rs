//! What features do to apps and windows. These wait for other apps, so call them off the engine
//! thread.

use crate::common::FINDER;
use anyhow::{Context, Result, anyhow, bail};
use nitfix_platform::{Rect, apps, apps::App, ax::Element, log, screens, spaces, windows};
use serde::Deserialize;
use std::time::{Duration, Instant};

/// Apps with a Dock icon, without this one.
pub fn regular_apps() -> Vec<App> {
    apps::running().into_iter().filter(|app| app.regular && app.pid != own_pid()).collect()
}

fn own_pid() -> i32 {
    std::process::id() as i32
}

/// The app the person works in. Skips this app, which is in front while its settings are open.
pub fn front_app() -> Result<App> {
    if let Some(app) = apps::frontmost().filter(|app| app.pid != own_pid()) {
        return Ok(app);
    }
    let regular = regular_apps();
    windows::on_screen()
        .iter()
        .filter(|window| window.layer == 0)
        .find_map(|window| regular.iter().find(|app| app.pid == window.pid).cloned())
        .ok_or_else(|| anyhow!("No app is in front"))
}

/// Normal windows on the current Space, and minimized ones. No panels, sheets or dialogs.
pub fn standard_windows(pid: i32) -> Vec<Element> {
    let mut windows = Element::app(pid).windows().unwrap_or_default();
    windows.retain(is_standard);
    windows
}

/// A minimized window calls itself a dialog, but dialogs cannot be minimized.
pub fn is_standard(window: &Element) -> bool {
    window.string("AXSubrole").is_ok_and(|kind| kind == "AXStandardWindow") || is_minimized(window)
}

pub fn is_minimized(window: &Element) -> bool {
    window.flag("AXMinimized").unwrap_or(false)
}

/// Standard windows that show or are hidden with their app, front to back.
pub fn open_windows(pid: i32) -> Vec<Element> {
    let order: Vec<u32> =
        windows::on_screen().iter().filter(|window| window.pid == pid).map(|window| window.id).collect();
    let mut open: Vec<_> = standard_windows(pid).into_iter().filter(|window| !is_minimized(window)).collect();
    open.sort_by_key(|window| {
        let id = window.window_id().unwrap_or_default();
        order.iter().position(|other| *other == id).unwrap_or(usize::MAX)
    });
    open
}

pub fn minimized_windows(pid: i32) -> Vec<Element> {
    standard_windows(pid).into_iter().filter(is_minimized).collect()
}

/// Some apps refuse, for example while a sheet is open. The others still follow.
pub fn set_minimized(windows: &[Element], minimized: bool) {
    for window in windows {
        if let Err(error) = window.set_flag("AXMinimized", minimized) {
            log::info(format_args!("a window did not change: {error}"));
        }
    }
}

pub fn find_window(pid: i32, id: u32) -> Result<Element> {
    Element::app(pid)
        .windows()?
        .into_iter()
        .find(|window| window.window_id() == Ok(id))
        .ok_or_else(|| anyhow!("The window is gone"))
}

pub fn close_window(window: &Element) -> Result<()> {
    window.element("AXCloseButton").context("The window has no close button")?.perform("AXPress")?;
    Ok(())
}

/// Accessibility hides an app even where `NSRunningApplication` refuses.
pub fn hide(pid: i32) -> Result<()> {
    if Element::app(pid).set_flag("AXHidden", true).is_err() {
        apps::hide(pid)?;
    }
    Ok(())
}

/// Brings one window to the front and leaves the other windows of its app where they are.
pub fn focus(pid: i32, id: u32) -> Result<()> {
    let window = find_window(pid, id)?;
    let front = || apps::frontmost().map(|app| app.pid);
    let before = front();
    let raise = || {
        window.perform("AXRaise")?;
        // Not every window can be main.
        let _ = window.set_flag("AXMain", true);
        spaces::focus_window(pid, id)
    };
    raise()?;
    settle(
        || {
            std::thread::sleep(Duration::from_millis(100));
            let top = windows::on_screen().into_iter().find(|window| window.layer == 0).map(|window| window.id);
            // Someone who went on to a third app keeps it.
            top == Some(id) || ![Some(pid), before].contains(&front())
        },
        raise,
    )
}

/// An app that is just coming forward can drop the request to raise its window, so it is asked again.
fn settle(mut done: impl FnMut() -> bool, again: impl Fn() -> Result<()>) -> Result<()> {
    const RETRIES: u32 = 4;
    for _ in 0..RETRIES {
        if done() {
            return Ok(());
        }
        again()?;
    }
    Ok(())
}

/// Asks an app to quit, which may show its save dialogs. Finder never quits; its windows close.
pub fn quit(app: &App) -> Result<()> {
    if app.bundle == FINDER {
        for window in standard_windows(app.pid) {
            close_window(&window)?;
        }
        return Ok(());
    }
    apps::terminate(app.pid, false)
}

/// Asks an app to quit and waits until it did.
pub fn quit_and_wait(app: &App, limit: Duration) -> Result<()> {
    apps::terminate(app.pid, false)?;
    let deadline = Instant::now() + limit;
    while apps::find(&app.bundle).iter().any(|other| other.pid == app.pid) {
        if Instant::now() >= deadline {
            bail!("{} did not quit. Save your work, quit it and try again", app.name);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(())
}

/// The Spaces that are on a display now. Empty if macOS does not tell.
pub fn current_spaces() -> Vec<u64> {
    spaces::displays().unwrap_or_default().iter().map(|display| display.current).collect()
}

/// `listed` tells whether accessibility knows the window, which it only does for current Spaces.
fn is_open(on_screen: bool, spaces: &[u64], current: &[u64], listed: bool) -> bool {
    !spaces.is_empty() && (on_screen || listed || !spaces.iter().any(|space| current.contains(space)))
}

/// Real windows on any Space, also minimized and hidden ones. Leaves out invisible helper windows
/// and closed windows that their app keeps for later.
pub fn real_windows(pid: i32) -> Vec<u32> {
    let current = current_spaces();
    // Without an answer every window counts, because the callers quit apps that have none.
    let known: Option<Vec<u32>> =
        Element::app(pid).windows().ok().map(|all| all.iter().filter_map(|window| window.window_id().ok()).collect());
    let listed = |id: u32| known.as_ref().is_none_or(|known| known.contains(&id));
    windows::all()
        .iter()
        .filter(|window| {
            window.pid == pid && window.layer == 0 && window.bounds.width >= 50.0 && window.bounds.height >= 50.0
        })
        .filter(|window| {
            let spaces = spaces::of_window(window.id).unwrap_or_default();
            is_open(window.on_screen, &spaces, &current, listed(window.id))
        })
        .map(|window| window.id)
        .collect()
}

/// Runs `work` for every app at once, so one hung app does not hold up the rest.
pub fn for_each(apps: &[App], work: impl Fn(&App) + Sync) {
    std::thread::scope(|scope| {
        for app in apps {
            scope.spawn(|| work(app));
        }
    });
}

/// The usable area of the display that shows most of a window.
pub fn area_for(frame: Rect) -> Result<Rect> {
    let overlap = |area: &Rect| {
        let width = (frame.x + frame.width).min(area.x + area.width) - frame.x.max(area.x);
        let height = (frame.y + frame.height).min(area.y + area.height) - frame.y.max(area.y);
        width.max(0.0) * height.max(0.0)
    };
    screens::all()?
        .iter()
        .max_by(|a, b| overlap(&a.frame).total_cmp(&overlap(&b.frame)))
        .map(|screen| screen.visible)
        .ok_or_else(|| anyhow!("No display is attached"))
}

/// The choices that several features offer for a click on an app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AppAction {
    Quit,
    ForceQuit,
    Hide,
    Minimize,
    /// Brings the rearmost window forward, so repeating it visits them all.
    Cycle,
}

impl AppAction {
    pub fn perform(self, app: &App) -> Result<()> {
        match self {
            Self::Quit => quit(app),
            Self::ForceQuit => apps::terminate(app.pid, true),
            Self::Hide => hide(app.pid),
            Self::Minimize => {
                set_minimized(&open_windows(app.pid), true);
                Ok(())
            }
            Self::Cycle => {
                let Some(last) = open_windows(app.pid).pop() else { return apps::activate(app.pid) };
                focus(app.pid, last.window_id()?)
            }
        }
    }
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

    #[test]
    fn a_window_that_stays_behind_is_raised_again_until_it_is_in_front() {
        let asked = std::cell::Cell::new(0);
        let again = || {
            asked.set(asked.get() + 1);
            Ok(())
        };
        settle(|| true, again).expect("settled");
        assert_eq!(asked.get(), 0, "no second request for a window in front");
        settle(|| asked.get() == 2, again).expect("settled");
        assert_eq!(asked.get(), 2);
        settle(|| false, again).expect("gives up");
        assert_eq!(asked.get(), 6);
    }
}
