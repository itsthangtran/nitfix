//! Running apps, launching, and default handlers.

use crate::{main_thread, spaces, windows};
use anyhow::{Context, Result, anyhow, bail};
use block2::RcBlock;
use objc2::{rc::Retained, rc::autoreleasepool};
use objc2_app_kit::{
    NSApplicationActivationOptions, NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace,
    NSWorkspaceOpenConfiguration,
};
use objc2_foundation::{NSArray, NSBundle, NSError, NSString, NSURL};
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};

const OPEN_TIMEOUT: Duration = Duration::from_secs(5);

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

/// Can miss an app for a moment after its start.
pub fn running() -> Vec<App> {
    autoreleasepool(|_| NSWorkspace::sharedWorkspace().runningApplications().iter().map(|app| describe(&app)).collect())
}

/// Asks whether a shortcut may run, and stays in front of the person's app while the allowed action works.
const SHORTCUTS_QUESTION: &str = "com.apple.WorkflowKit.ShortcutsViewService";

/// The app a person works in.
pub fn frontmost() -> Option<App> {
    autoreleasepool(|_| {
        let front = describe(&*by_pid(spaces::front_pid().ok()?).ok()?);
        if front.bundle != SHORTCUTS_QUESTION {
            return Some(front);
        }
        let behind = windows::on_screen().into_iter().find(|window| window.layer == 0 && window.pid != front.pid);
        Some(describe(&*by_pid(behind?.pid).ok()?))
    })
}

/// Whether Shortcuts asks if a shortcut may run, or runs the action that was just allowed.
pub fn shortcuts_question_in_front() -> bool {
    autoreleasepool(|_| {
        let front = spaces::front_pid().and_then(by_pid);
        front.is_ok_and(|app| app.bundleIdentifier().is_some_and(|id| id.to_string() == SHORTCUTS_QUESTION))
    })
}

/// Waits until the question is gone, at most `limit`. Its end is an app switch, which closes an open menu bar window.
pub fn wait_for_shortcuts_question(limit: Duration) {
    let end = Instant::now() + limit;
    while shortcuts_question_in_front() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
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

pub fn unhide(pid: i32) -> Result<()> {
    accepted(by_pid(pid)?.unhide(), "show")
}

/// Asks the app to quit, which may show its save dialogs. `force` ends it at once.
pub fn terminate(pid: i32, force: bool) -> Result<()> {
    let app = by_pid(pid)?;
    accepted(if force { app.forceTerminate() } else { app.terminate() }, "quit")
}

/// Where the app with this bundle id is installed.
pub fn locate(bundle: &str) -> Option<PathBuf> {
    app_url(bundle).ok()?.to_file_path()
}

pub fn bundle_id(app: &Path) -> Option<String> {
    let url = NSURL::from_file_path(app)?;
    Some(NSBundle::bundleWithURL(&url)?.bundleIdentifier()?.to_string())
}

fn app_url(bundle: &str) -> Result<Retained<NSURL>> {
    NSWorkspace::sharedWorkspace()
        .URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle))
        .ok_or_else(|| anyhow!("{bundle} is not installed"))
}

fn file_url(path: &Path) -> Result<Retained<NSURL>> {
    NSURL::from_file_path(path).with_context(|| format!("{} is not a valid path", path.display()))
}

fn url(text: &str) -> Result<Retained<NSURL>> {
    NSURL::URLWithString(&NSString::from_str(text)).with_context(|| format!("{text} is not a valid URL"))
}

/// Waits for an asynchronous reply. A slow launch is not a failure, so silence counts as success.
fn settled(rx: &mpsc::Receiver<Option<String>>) -> Result<()> {
    match main_thread::wait(rx, OPEN_TIMEOUT) {
        Some(Some(message)) => bail!(message),
        _ => Ok(()),
    }
}

fn message(error: *mut NSError) -> Option<String> {
    unsafe { error.as_ref() }.map(|error| error.localizedDescription().to_string())
}

/// Starts the app, or brings a running one forward when `activate` is set.
pub fn launch(bundle: &str, activate: bool) -> Result<()> {
    let app = app_url(bundle)?;
    let configuration = NSWorkspaceOpenConfiguration::configuration();
    configuration.setActivates(activate);
    let (tx, rx) = mpsc::channel();
    let done = RcBlock::new(move |_: *mut NSRunningApplication, error: *mut NSError| {
        let _ = tx.send(message(error));
    });
    NSWorkspace::sharedWorkspace().openApplicationAtURL_configuration_completionHandler(
        &app,
        &configuration,
        Some(&done),
    );
    settled(&rx)
}

/// Opens a web link, a deep link, or a settings pane in its default app.
pub fn open_url(target: &str) -> Result<()> {
    if NSWorkspace::sharedWorkspace().openURL(&*url(target)?) {
        Ok(())
    } else {
        Err(anyhow!("No app can open {target}"))
    }
}

pub fn open_url_with(target: &str, bundle: &str) -> Result<()> {
    open_with(&[url(target)?], &*app_url(bundle)?)
}

/// Opens files and folders, in `bundle` when given, otherwise in each item's default app.
pub fn open_paths(paths: &[PathBuf], bundle: Option<&str>) -> Result<()> {
    let urls = paths.iter().map(|path| file_url(path)).collect::<Result<Vec<_>>>()?;
    if let Some(bundle) = bundle {
        return open_with(&urls, &*app_url(bundle)?);
    }
    let workspace = NSWorkspace::sharedWorkspace();
    for (url, path) in urls.iter().zip(paths) {
        if !workspace.openURL(url) {
            bail!("No app can open {}", path.display());
        }
    }
    Ok(())
}

fn open_with(urls: &[Retained<NSURL>], app: &NSURL) -> Result<()> {
    let (tx, rx) = mpsc::channel();
    let done = RcBlock::new(move |_: *mut NSRunningApplication, error: *mut NSError| {
        let _ = tx.send(message(error));
    });
    NSWorkspace::sharedWorkspace().openURLs_withApplicationAtURL_configuration_completionHandler(
        &NSArray::from_retained_slice(urls),
        app,
        &NSWorkspaceOpenConfiguration::configuration(),
        Some(&done),
    );
    settled(&rx)
}

/// Bundle id of the default app for a URL scheme such as `https`.
pub fn default_for_scheme(scheme: &str) -> Option<String> {
    let app = NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&*url(&format!("{scheme}://")).ok()?)?;
    bundle_id(&app.to_file_path()?)
}

/// Bundle id of the default app for this file.
pub fn default_for_file(path: &Path) -> Option<String> {
    let app = NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&*file_url(path).ok()?)?;
    bundle_id(&app.to_file_path()?)
}

/// Every installed app able to open the file, best match first.
pub fn handlers_for_file(path: &Path) -> Vec<PathBuf> {
    let Ok(url) = file_url(path) else { return Vec::new() };
    NSWorkspace::sharedWorkspace()
        .URLsForApplicationsToOpenURL(&url)
        .iter()
        .filter_map(|app| app.to_file_path())
        .collect()
}

/// The system may ask the user to confirm a new browser or mail app.
pub fn set_default_for_scheme(scheme: &str, bundle: &str) -> Result<()> {
    let (tx, rx) = mpsc::channel();
    let done = RcBlock::new(move |error: *mut NSError| {
        let _ = tx.send(message(error));
    });
    NSWorkspace::sharedWorkspace().setDefaultApplicationAtURL_toOpenURLsWithScheme_completionHandler(
        &*app_url(bundle)?,
        &NSString::from_str(scheme),
        Some(&done),
    );
    settled(&rx)
}

/// Makes `bundle` the default for every file of this file's type.
pub fn set_default_for_type_of(path: &Path, bundle: &str) -> Result<()> {
    let (tx, rx) = mpsc::channel();
    let done = RcBlock::new(move |error: *mut NSError| {
        let _ = tx.send(message(error));
    });
    NSWorkspace::sharedWorkspace().setDefaultApplicationAtURL_toOpenContentTypeOfFileAtURL_completionHandler(
        &*app_url(bundle)?,
        &*file_url(path)?,
        Some(&done),
    );
    settled(&rx)
}
