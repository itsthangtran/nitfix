//! Running apps and opening links.

use crate::spaces;
use anyhow::{Context, Result, anyhow};
use objc2::{rc::Retained, rc::autoreleasepool};
use objc2_app_kit::{NSApplicationActivationOptions, NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace};
use objc2_foundation::{NSBundle, NSString, NSURL};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct App {
    pub pid: i32,
    /// Empty for a process without one.
    pub bundle: String,
    pub name: String,
    pub path: Option<PathBuf>,
    pub active: bool,
    pub hidden: bool,
    /// Has a Dock icon, unlike menu bar apps and agents.
    pub regular: bool,
}

/// AppKit answers `isActive`, `isHidden` and `frontmostApplication` from copies that can be seconds out of date, so
/// those come from the system.
pub(crate) fn describe(app: &NSRunningApplication) -> App {
    let pid = app.processIdentifier();
    App {
        pid,
        bundle: app.bundleIdentifier().map(|id| id.to_string()).unwrap_or_default(),
        name: app.localizedName().map(|name| name.to_string()).unwrap_or_default(),
        path: app.bundleURL().and_then(|url| url.to_file_path()),
        active: spaces::front_pid().is_ok_and(|front| front == pid),
        hidden: spaces::is_hidden(pid).unwrap_or_default(),
        regular: app.activationPolicy() == NSApplicationActivationPolicy::Regular,
    }
}

/// None once the app quit. There is no list of all apps here: the one that AppKit keeps can be out
/// of date until something else asks about an app.
pub fn get(pid: i32) -> Option<App> {
    autoreleasepool(|_| Some(describe(&*by_pid(pid).ok()?)))
}

/// The app a person works in.
pub fn frontmost() -> Option<App> {
    get(spaces::front_pid().ok()?)
}

pub fn find(bundle: &str) -> Vec<App> {
    autoreleasepool(|_| {
        NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(bundle))
            .iter()
            .map(|app| describe(&app))
            .collect()
    })
}

fn by_pid(pid: i32) -> Result<Retained<NSRunningApplication>> {
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
        .ok_or_else(|| anyhow!("The app is no longer running"))
}

fn accepted(done: bool, action: &str) -> Result<()> {
    if done { Ok(()) } else { Err(anyhow!("The app refused to {action}")) }
}

/// Brings all windows forward.
pub fn activate(pid: i32) -> Result<()> {
    accepted(by_pid(pid)?.activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows), "come to the front")
}

/// AppKit answers `false` even when the app hides a moment later, so its answer says nothing.
pub fn hide(pid: i32) -> Result<()> {
    by_pid(pid)?.hide();
    Ok(())
}

/// Asks the app to quit, which may show its save dialogs. `force` ends it at once.
pub fn terminate(pid: i32, force: bool) -> Result<()> {
    let app = by_pid(pid)?;
    accepted(if force { app.forceTerminate() } else { app.terminate() }, "quit")
}

pub fn bundle_id(app: &Path) -> Option<String> {
    let url = NSURL::from_file_path(app)?;
    Some(NSBundle::bundleWithURL(&url)?.bundleIdentifier()?.to_string())
}

fn url(text: &str) -> Result<Retained<NSURL>> {
    NSURL::URLWithString(&NSString::from_str(text)).with_context(|| format!("{text} is not a valid URL"))
}

/// Opens a web link, a deep link, or a settings pane in its default app.
pub fn open_url(target: &str) -> Result<()> {
    if NSWorkspace::sharedWorkspace().openURL(&*url(target)?) {
        Ok(())
    } else {
        Err(anyhow!("No app can open {target}"))
    }
}
