//! Clears notifications through the interface of Notification Center.

use anyhow::{Context, Result, bail};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output};
use nitfix_platform::{
    apps,
    ax::{Element, Error},
    log, panels, system_strings,
};
use std::{
    path::Path,
    sync::{LazyLock, Mutex},
    thread,
    time::{Duration, Instant},
};

const CENTER: &str = "com.apple.notificationcenterui";
const MENU_BAR_AGENT: &str = "com.apple.MenuBarAgent";
const CLOCK: &str = "com.apple.menuextra.clock";
/// Exists only while Notification Center is open.
const OPEN_MARK: &str = "widget-editor-button";
const CLEAR_MENU: &str = "xmark";
const WORDS: &str = "/System/Library/CoreServices/NotificationCenter.app/Contents/Resources/Localizable.loctable";
const TIME_LIMIT: Duration = Duration::from_secs(12);

/// Two jobs at once would press things the other one is about to press.
static WORK: Mutex<()> = Mutex::new(());

static CLOSE_WORDS: LazyLock<Vec<String>> = LazyLock::new(|| words("Close"));
static CLEAR_WORDS: LazyLock<Vec<String>> = LazyLock::new(|| words("Clear All"));

fn words(key: &str) -> Vec<String> {
    let mut words: Vec<String> =
        system_strings::read(Path::new(WORDS), &[key]).into_iter().filter_map(|mut row| row.remove(key)).collect();
    words.push(key.into());
    words
}

/// Custom actions are named `Name:Close`, followed by lines with internals.
fn action_name(action: &str) -> Option<&str> {
    action.strip_prefix("Name:")?.lines().next().map(str::trim)
}

/// The system adds its own actions after those of the app, which may use the same word.
fn action_named<'a>(actions: &'a [String], words: &[String]) -> Option<&'a str> {
    let is_match = |action: &&String| action_name(action).is_some_and(|name| words.iter().any(|word| word == name));
    actions.iter().rev().find(is_match).map(String::as_str)
}

fn app(bundle: &str) -> Option<Element> {
    apps::find(bundle).first().map(|app| Element::app(app.pid))
}

fn has(element: &Element, attribute: &str, value: &str) -> bool {
    element.string(attribute).is_ok_and(|found| found == value)
}

/// Depth-first search through children, `depth` levels down.
fn search(root: &Element, depth: usize, wanted: &dyn Fn(&Element) -> bool) -> Option<Element> {
    if wanted(root) {
        return Some(root.clone());
    }
    let children = if depth == 0 { return None } else { root.elements("AXChildren").unwrap_or_default() };
    children.iter().find_map(|child| search(child, depth - 1, wanted))
}

/// Every match in reading order, without looking inside a match.
fn collect(element: &Element, depth: usize, wanted: &dyn Fn(&Element) -> bool, found: &mut Vec<Element>) {
    if wanted(element) {
        found.push(element.clone());
    } else if depth > 0 {
        let children = element.elements("AXChildren").unwrap_or_default();
        children.iter().for_each(|child| collect(child, depth - 1, wanted, found));
    }
}

/// An app that shows a menu or closes a window may answer too late, which is not a failure.
fn act(element: &Element, action: &str) -> Result<()> {
    match element.perform(action) {
        Ok(()) | Err(Error::Timeout | Error::Gone) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn press(element: &Element) -> Result<()> {
    act(element, "AXPress")
}

/// Polls until `check` finds something.
fn wait<T>(limit: Duration, check: impl Fn() -> Option<T>) -> Option<T> {
    let end = Instant::now() + limit;
    loop {
        if let Some(found) = check() {
            return Some(found);
        }
        if Instant::now() >= end {
            return None;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// The windows of Notification Center without desktop widgets.
fn center_windows() -> Vec<Element> {
    let windows = app(CENTER).and_then(|app| app.windows().ok()).unwrap_or_default();
    windows.into_iter().filter(|window| !has(window, "AXSubrole", "AXUnknown")).collect()
}

fn find(id: &str) -> Option<Element> {
    center_windows().iter().find_map(|window| search(window, 12, &|element| has(element, "AXIdentifier", id)))
}

fn is_notification(subrole: &str) -> bool {
    matches!(
        subrole,
        "AXNotificationCenterBanner"
            | "AXNotificationCenterAlert"
            | "AXNotificationCenterBannerStack"
            | "AXNotificationCenterAlertStack"
    )
}

/// Banners on the screen and everything in Notification Center while it is open, newest first.
fn notifications() -> Vec<Element> {
    let mut found = Vec::new();
    let wanted = |element: &Element| element.string("AXSubrole").is_ok_and(|subrole| is_notification(&subrole));
    center_windows().iter().for_each(|window| collect(window, 12, &wanted, &mut found));
    found
}

fn id(notification: &Element) -> String {
    notification.string("AXIdentifier").unwrap_or_default()
}

fn dismiss(notification: &Element) -> Result<()> {
    let actions = notification.actions()?;
    match action_named(&actions, &CLOSE_WORDS).or_else(|| action_named(&actions, &CLEAR_WORDS)) {
        Some(action) => act(notification, action),
        None => bail!("This notification has no button to close it"),
    }
}

/// Dismisses until the notification is really gone: one that still slides in ignores the first try.
fn close(notification: &Element, name: &str) -> Result<()> {
    let is_gone = || notifications().iter().all(|other| id(other) != name).then_some(());
    for _ in 0..3 {
        let result = dismiss(notification);
        if wait(Duration::from_millis(700), is_gone).is_some() {
            return Ok(());
        }
        result?;
    }
    bail!("The notification did not close")
}

/// Dismisses one after the other and reads the list again each time, since the rest moves up.
fn dismiss_every() -> Result<()> {
    let start = Instant::now();
    let mut stuck: Vec<String> = Vec::new();
    while start.elapsed() < TIME_LIMIT {
        let next = notifications().into_iter().map(|item| (id(&item), item)).find(|(name, _)| !stuck.contains(name));
        let Some((name, notification)) = next else { break };
        if let Err(error) = close(&notification, &name) {
            log::error(format_args!("notification: {error:#}"));
            stuck.push(name);
        }
    }
    if !stuck.is_empty() {
        bail!("{} notifications could not be dismissed", stuck.len());
    }
    Ok(())
}

fn press_clock() -> Result<()> {
    let bar = app(MENU_BAR_AGENT).context("The menu bar is not running")?.element("AXExtrasMenuBar")?;
    let is_clock = |element: &Element| has(element, "AXRole", "AXMenuBarItem") && has(element, "AXIdentifier", CLOCK);
    press(&search(&bar, 3, &is_clock).context("The clock is not in the menu bar")?)
}

fn clear_all() -> Result<()> {
    let Ok(_working) = WORK.lock() else { bail!("Notifications stopped after an internal error") };
    let was_open = find(OPEN_MARK).is_some();
    if !was_open {
        press_clock()?;
        if wait(Duration::from_secs(3), || find(OPEN_MARK)).is_none() {
            bail!("Notification Center did not open");
        }
        // Older notifications slide in after the panel.
        wait(Duration::from_millis(700), || find(CLEAR_MENU));
    }
    let result = clear_open_center();
    if !was_open && find(OPEN_MARK).is_some() {
        press_clock()?;
    }
    result
}

fn clear_open_center() -> Result<()> {
    if let Some(menu) = find(CLEAR_MENU) {
        press(&menu)?;
        // The last entry clears everything and the one before only banners.
        let last = wait(Duration::from_secs(2), || {
            let mut entries = Vec::new();
            let wanted = |element: &Element| has(element, "AXRole", "AXMenuItem");
            center_windows().iter().for_each(|window| collect(window, 14, &wanted, &mut entries));
            entries.pop()
        });
        if let Some(entry) = last {
            press(&entry)?;
            wait(Duration::from_secs(2), || notifications().is_empty().then_some(()));
        }
    }
    dismiss_every()
}

pub struct ClearNotifications;

impl Feature for ClearNotifications {
    fn id(&self) -> FeatureId {
        FeatureId::ClearAllNotifications
    }

    fn run(&mut self, _: &Invocation, _: &dyn Host) -> Result<Output> {
        let title = self.id().descriptor().title;
        thread::Builder::new().name("nitfix-notifications".into()).spawn(move || {
            if let Err(error) = clear_all() {
                panels::failure(&format!("{title} did not work"), &error);
                log::error(format_args!("clear notifications: {error:#}"));
            }
        })?;
        Ok(Output::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn actions(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn the_systems_own_close_action_wins_and_others_are_never_used() {
        let words = actions(&["Close", "Schließen"]);
        let found =
            actions(&["AXPress", "Name:Close\nTarget:app", "Name:Reply\nTarget:app", "Name:Close\nTarget:system"]);
        assert_eq!(action_named(&found, &words), Some("Name:Close\nTarget:system"));
        assert_eq!(action_named(&actions(&["Name:Schließen\nTarget:0x0"]), &words), Some("Name:Schließen\nTarget:0x0"));
        assert_eq!(action_named(&actions(&["AXPress", "Name:Delete\nTarget:app"]), &words), None);
    }

    #[test]
    fn close_words_exist_in_other_languages() {
        assert!(CLOSE_WORDS.iter().any(|word| word == "Schließen"));
        assert!(CLEAR_WORDS.iter().any(|word| word == "Clear All"));
    }

    #[test]
    fn widgets_and_headings_are_not_notifications() {
        assert!(is_notification("AXNotificationCenterAlert") && is_notification("AXNotificationCenterBannerStack"));
        assert!(!is_notification("AXUnknown") && !is_notification(""));
    }
}
