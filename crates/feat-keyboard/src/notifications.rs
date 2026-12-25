//! Dismisses and opens notifications through the interface of Notification Center.

use crate::{
    elements::{self, MENU_BAR_AGENT},
    util,
};
use anyhow::{Result, bail};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output, Signal};
use nitfix_platform::{
    ax::{Element, Observer},
    log, system_strings,
};
use serde_json::Value;
use std::{
    path::Path,
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const CENTER: &str = "com.apple.notificationcenterui";
const CLOCK: &str = "com.apple.menuextra.clock";
/// Exists only while Notification Center is open.
const OPEN_MARK: &str = "widget-editor-button";
const CLEAR_MENU: &str = "xmark";
const WORDS: &str = "/System/Library/CoreServices/NotificationCenter.app/Contents/Resources/Localizable.loctable";
const AUTOMATION_WORDS: &str =
    "/System/Library/PrivateFrameworks/VoiceShortcuts.framework/Resources/Localizable.loctable";
const TIME_LIMIT: Duration = Duration::from_secs(12);
/// Notification Center can restart, which ends the watch.
const RECHECK: Duration = Duration::from_secs(20);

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

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Single,
    Stack,
    /// Titles the older notifications below the visible ones.
    Heading,
}

fn kind(role: &str, subrole: &str) -> Option<Kind> {
    match subrole {
        "AXNotificationCenterBanner" | "AXNotificationCenterAlert" => Some(Kind::Single),
        "AXNotificationCenterBannerStack" | "AXNotificationCenterAlertStack" => Some(Kind::Stack),
        _ => (role == "AXHeading").then_some(Kind::Heading),
    }
}

struct Item {
    element: Element,
    kind: Kind,
    id: String,
}

fn collect(element: &Element, depth: usize, items: &mut Vec<Item>) {
    let text = |name| element.string(name).unwrap_or_default();
    if let Some(kind) = kind(&text("AXRole"), &text("AXSubrole")) {
        items.push(Item { element: element.clone(), kind, id: text("AXIdentifier") });
    } else if depth > 0 {
        element.elements("AXChildren").unwrap_or_default().iter().for_each(|child| collect(child, depth - 1, items));
    }
}

/// The windows of Notification Center without desktop widgets.
fn panels() -> Vec<Element> {
    let Some((_, app)) = elements::app(CENTER) else { return Vec::new() };
    let windows = app.windows().unwrap_or_default();
    windows.into_iter().filter(|window| !elements::has(window, "AXSubrole", "AXUnknown")).collect()
}

/// Everything listed, newest first.
fn listed() -> Vec<Item> {
    let mut items = Vec::new();
    panels().iter().for_each(|window| collect(window, 12, &mut items));
    items
}

/// Only what is on screen as a banner or alert.
fn visible() -> Vec<Item> {
    let mut items = listed();
    let end = items.iter().position(|item| item.kind == Kind::Heading).unwrap_or(items.len());
    items.truncate(end);
    items
}

fn find(id: &str) -> Option<Element> {
    panels()
        .iter()
        .find_map(|window| elements::search(window, 12, &|element| elements::has(element, "AXIdentifier", id)))
}

fn dismiss(item: &Item) -> Result<()> {
    let actions = item.element.actions()?;
    match action_named(&actions, &CLOSE_WORDS).or_else(|| action_named(&actions, &CLEAR_WORDS)) {
        Some(action) => elements::act(&item.element, action),
        None => bail!("This notification has no button to close it"),
    }
}

/// Dismisses until the notification is really gone: one that still slides in ignores the first try.
fn close(item: &Item, read: fn() -> Vec<Item>) -> Result<()> {
    let is_gone = || read().iter().all(|other| other.id != item.id).then_some(());
    for _ in 0..3 {
        let result = dismiss(item);
        if elements::wait(Duration::from_millis(700), is_gone).is_some() {
            return Ok(());
        }
        result?;
    }
    bail!("The notification did not close")
}

/// Dismisses one after the other and reads the list again each time, since the rest moves up.
fn dismiss_every(read: fn() -> Vec<Item>, wanted: impl Fn(&Item) -> bool) -> Result<()> {
    let start = Instant::now();
    let mut stuck: Vec<String> = Vec::new();
    while start.elapsed() < TIME_LIMIT {
        let next =
            read().into_iter().find(|item| item.kind != Kind::Heading && !stuck.contains(&item.id) && wanted(item));
        let Some(item) = next else { break };
        if let Err(error) = close(&item, read) {
            log::error(format_args!("notification: {error:#}"));
            stuck.push(item.id);
        }
    }
    if !stuck.is_empty() {
        bail!("{} notifications could not be dismissed", stuck.len());
    }
    Ok(())
}

fn press_clock() -> Result<()> {
    let (_, clock) = elements::menu_bar_item(MENU_BAR_AGENT, &[CLOCK])?;
    elements::press(&clock)
}

fn clear_all() -> Result<()> {
    let was_open = find(OPEN_MARK).is_some();
    if !was_open {
        press_clock()?;
        if elements::wait(Duration::from_secs(3), || find(OPEN_MARK)).is_none() {
            bail!("Notification Center did not open");
        }
        // Older notifications slide in after the panel.
        elements::wait(Duration::from_millis(700), || find(CLEAR_MENU));
    }
    let result = clear_open_center();
    if !was_open && find(OPEN_MARK).is_some() {
        press_clock()?;
    }
    result
}

fn clear_open_center() -> Result<()> {
    if let Some(menu) = find(CLEAR_MENU) {
        elements::press(&menu)?;
        // The last entry clears everything and the one before only banners.
        let last = elements::wait(Duration::from_secs(2), || {
            let mut entries = Vec::new();
            panels().iter().for_each(|window| menu_items(window, 14, &mut entries));
            entries.pop()
        });
        if let Some(entry) = last {
            elements::press(&entry)?;
            elements::wait(Duration::from_secs(2), || {
                listed().iter().all(|item| item.kind == Kind::Heading).then_some(())
            });
        }
    }
    dismiss_every(listed, |_| true)
}

fn menu_items(element: &Element, depth: usize, found: &mut Vec<Element>) {
    if elements::has(element, "AXRole", "AXMenuItem") {
        found.push(element.clone());
    } else if depth > 0 {
        element.elements("AXChildren").unwrap_or_default().iter().for_each(|child| menu_items(child, depth - 1, found));
    }
}

/// The newest notification. A stack without the wanted action opens first.
fn top(is_enough: impl Fn(&Item) -> bool) -> Result<Option<Item>> {
    let first = || visible().into_iter().next();
    let Some(item) = first() else { return Ok(None) };
    if item.kind != Kind::Stack || is_enough(&item) {
        return Ok(Some(item));
    }
    elements::press(&item.element)?;
    let expanded = elements::wait(Duration::from_secs(2), || first().filter(|item| item.kind == Kind::Single));
    Ok(Some(expanded.unwrap_or(item)))
}

#[derive(Clone, Copy)]
pub enum Action {
    ClearAll,
    ClearVisible,
    ClearTop,
    ClickTop,
}

impl Action {
    fn perform(self) -> Result<()> {
        let Ok(_working) = WORK.lock() else { bail!("Notifications stopped after an internal error") };
        match self {
            Self::ClearAll => clear_all(),
            Self::ClearVisible => dismiss_every(visible, |_| true),
            Self::ClearTop => {
                let can_close = |item: &Item| {
                    item.element.actions().is_ok_and(|actions| action_named(&actions, &CLOSE_WORDS).is_some())
                };
                top(can_close)?.map_or(Ok(()), |item| close(&item, visible))
            }
            Self::ClickTop => top(|_| false)?.map_or(Ok(()), |item| elements::press(&item.element)),
        }
    }
}

impl Feature for Action {
    fn id(&self) -> FeatureId {
        match self {
            Self::ClearAll => FeatureId::ClearAllNotifications,
            Self::ClearVisible => FeatureId::ClearVisibleNotifications,
            Self::ClearTop => FeatureId::ClearTopNotification,
            Self::ClickTop => FeatureId::ClickTopNotification,
        }
    }

    fn run(&mut self, _: &Invocation, _: &dyn Host) -> Result<Output> {
        let action = *self;
        util::background("notifications", move || action.perform())?;
        Ok(Output::default())
    }
}

/// `Running your automation` in every language.
fn notices() -> Vec<String> {
    const PATTERN: &str = "Running %@";
    const SUBJECT: &str = "your automation";
    let rows = system_strings::read(Path::new(AUTOMATION_WORDS), &[PATTERN, SUBJECT]);
    let mut notices: Vec<String> = rows.iter().map(|row| normal(&row[PATTERN].replace("%@", &row[SUBJECT]))).collect();
    notices.push(normal(&PATTERN.replace("%@", SUBJECT)));
    notices
}

fn normal(text: &str) -> String {
    text.trim().trim_end_matches(['.', '…']).to_lowercase()
}

fn is_notice(notices: &[String], texts: &[String]) -> bool {
    texts.iter().any(|text| notices.contains(&normal(text)))
}

fn texts(item: &Item) -> Vec<String> {
    ["title", "body"]
        .iter()
        .filter_map(|id| {
            elements::search(&item.element, 4, &|element| elements::has(element, "AXIdentifier", id))?
                .string("AXValue")
                .ok()
        })
        .collect()
}

#[derive(Default)]
struct Scan {
    running: AtomicBool,
    again: AtomicBool,
}

#[derive(Default)]
pub struct AutomationNotices {
    notices: Arc<Vec<String>>,
    scan: Arc<Scan>,
    watch: Option<(i32, Observer)>,
}

impl AutomationNotices {
    /// Attaches to Notification Center again if it restarted.
    fn attach(&mut self, host: &dyn Host) -> Result<()> {
        let Some((pid, _)) = elements::app(CENTER) else {
            self.watch = None;
            return Ok(());
        };
        if self.watch.as_ref().is_some_and(|(watched, _)| *watched == pid) {
            return Ok(());
        }
        let post = host.poster(self.id());
        let observer = Observer::new(pid, move |_, _| post("changed", Value::Null))?;
        for notification in ["AXWindowCreated", "AXLayoutChanged"] {
            observer.add(None, notification)?;
        }
        self.watch = Some((pid, observer));
        self.look()
    }

    fn look(&self) -> Result<()> {
        self.scan.again.store(true, Ordering::Release);
        if self.scan.running.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        let (scan, notices) = (self.scan.clone(), self.notices.clone());
        util::background("automation-notices", move || {
            let mut result = Ok(());
            loop {
                while scan.again.swap(false, Ordering::AcqRel) {
                    let _working = WORK.lock();
                    result = dismiss_every(visible, |item| is_notice(&notices, &texts(item)));
                }
                scan.running.store(false, Ordering::Release);
                // A change between these two lines found the scan still running.
                if !scan.again.load(Ordering::Acquire) || scan.running.swap(true, Ordering::AcqRel) {
                    return result;
                }
            }
        })
        .inspect_err(|_| self.scan.running.store(false, Ordering::Release))
    }
}

impl Feature for AutomationNotices {
    fn id(&self) -> FeatureId {
        FeatureId::DismissAutomationNotices
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        if self.notices.is_empty() {
            self.notices = Arc::new(notices());
        }
        self.watch = None;
        host.wake_after(self.id(), RECHECK, 1);
        self.attach(host)
    }

    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        self.watch = None;
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        match signal {
            Signal::Custom { name: "changed", .. } => self.look(),
            Signal::Timer { .. } => {
                host.wake_after(self.id(), RECHECK, 1);
                self.attach(host)
            }
            _ => Ok(()),
        }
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
    fn only_the_exact_notice_is_recognised() {
        let notices = notices();
        assert!(is_notice(&notices, &actions(&["Running your automation"])));
        assert!(is_notice(&notices, &actions(&["Shortcuts", "Running your automation…"])));
        assert!(is_notice(&notices, &actions(&["deine Automation läuft"])));
        assert!(!is_notice(&notices, &actions(&["Mia", "I am running your automation again"])));
        assert!(!is_notice(&notices, &[]));
    }

    #[test]
    fn stacks_and_headings_are_told_apart() {
        assert_eq!(kind("AXGroup", "AXNotificationCenterAlert"), Some(Kind::Single));
        assert_eq!(kind("AXGroup", "AXNotificationCenterBannerStack"), Some(Kind::Stack));
        assert_eq!(kind("AXHeading", ""), Some(Kind::Heading));
        assert_eq!(kind("AXGroup", ""), None);
    }
}
