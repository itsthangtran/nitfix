//! AirDrop: move received files, keep Finder in the background, and pick the target device.

use crate::{
    downloads::{is_known, known_files, state_reply},
    files, jobs,
    settling::{self, Settling, local_downloads, top_item},
    tool::{name, option, said, text},
};
use anyhow::{Context, Result, bail};
use nitfix_core::{
    Feature, FeatureId, Host, Invocation, Mods, MouseButton, Output, Signal, Synth,
    settings::{Control, OptionSpec},
};
use nitfix_platform::{apps, ax, file_meta, log, synth};
use serde_json::Value;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

const FINDER: &str = "com.apple.finder";

/// AirDrop marks what it receives with the name of its system process, or with the sender.
fn came_by_airdrop(path: &Path) -> bool {
    match file_meta::quarantine_agent(path) {
        Some(agent) => agent.eq_ignore_ascii_case("sharingd") || agent.eq_ignore_ascii_case("AirDrop"),
        None => {
            let has = |key: &str| file_meta::xattr(path, &format!("com.apple.metadata:{key}")).is_some();
            // Mail also records a sender, together with the message.
            has("kMDItemOriginSenderDisplayName") && !has("kMDItemOriginMessageID")
        }
    }
}

#[derive(Default)]
pub struct MoveReceived {
    settling: Settling,
    known: HashSet<(u64, u64)>,
}

const MOVE: FeatureId = FeatureId::AirdropMoveReceived;

fn received(known: &HashSet<(u64, u64)>, changed: &Path) -> Option<PathBuf> {
    let item = top_item(&[local_downloads()], changed)?;
    (!settling::is_partial(&item) && !is_known(known, &item) && came_by_airdrop(&item)).then_some(item)
}

impl Feature for MoveReceived {
    fn id(&self) -> FeatureId {
        MOVE
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        host.unwatch(MOVE);
        text(&host.options(MOVE), "folder").context("Choose the folder for received files first")?;
        self.settling = Settling::default();
        self.known = known_files(&[local_downloads()]);
        host.watch(MOVE, local_downloads());
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        match signal {
            Signal::PathChanged { path } => {
                if let Some(item) = received(&self.known, path) {
                    self.settling.note(item);
                    self.settling.schedule(MOVE, host);
                }
            }
            Signal::Timer { token } if Settling::is_tick(*token) => {
                let ready = self.settling.step(settling::read);
                self.settling.schedule(MOVE, host);
                let options = host.options(MOVE);
                if let Some(to) = text(&options, "folder").map(PathBuf::from).filter(|_| !ready.is_empty()) {
                    jobs::background(move || {
                        if let Err(error) = files::each(&ready, |item| files::move_into(item, &to)) {
                            log::error(format_args!("moving received files: {error:#}"));
                        }
                    });
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn run(&mut self, invocation: &Invocation, _host: &dyn Host) -> Result<Output> {
        state_reply(invocation).unwrap_or_else(|| Ok(said("on")))
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![option("folder", "Move received files to", Control::Folder)]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    /// A file from AirDrop appeared in Downloads.
    Received,
    /// Finder opened a window on Downloads.
    Window,
    FinderActive,
    OtherActive(i32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Effect {
    CloseWindow,
    Return(i32),
}

/// Finder reveals a received file right after, or just before, its change is reported here.
const BEFORE: Duration = Duration::from_secs(2);
const AFTER: Duration = Duration::from_secs(4);

/// Decides which Finder windows AirDrop opened, as opposed to the user.
#[derive(Default)]
struct Guard {
    received: Option<Instant>,
    window: Option<Instant>,
    finder: Option<Instant>,
    /// The app in use before Finder.
    other: Option<i32>,
}

impl Guard {
    fn step(&mut self, now: Instant, event: Event) -> Vec<Effect> {
        match event {
            Event::Received => self.received = Some(now),
            Event::Window => self.window = Some(now),
            Event::FinderActive => self.finder = Some(now),
            Event::OtherActive(pid) => {
                self.other = Some(pid);
                self.finder = None;
            }
        }
        let Some(received) = self.received else { return Vec::new() };
        let belongs = |at: Instant| at + BEFORE >= received && at <= received + AFTER;
        let mut effects = Vec::new();
        if self.window.is_some_and(belongs) {
            self.window = None;
            effects.push(Effect::CloseWindow);
        }
        if self.finder.is_some_and(belongs) {
            self.finder = None;
            effects.extend(self.other.map(Effect::Return));
        }
        effects
    }
}

#[derive(Default)]
pub struct NoFinderWindow {
    guard: Guard,
    known: HashSet<(u64, u64)>,
    observer: Option<ax::Observer>,
    /// New Finder windows seen by the observer, newest last.
    windows: Arc<Mutex<Vec<ax::Element>>>,
    /// New windows that have no title yet.
    untitled: Vec<(Instant, ax::Element)>,
    /// The newest window on Downloads.
    window: Option<ax::Element>,
}

const NO_WINDOW: FeatureId = FeatureId::AirdropNoFinderWindow;
const TITLE_WAIT: Duration = Duration::from_secs(2);

impl NoFinderWindow {
    /// Finder can be off or restarting; its launch brings us back here.
    fn observe(&mut self, host: &dyn Host) -> Result<()> {
        self.observer = None;
        let Some(finder) = apps::find(FINDER).into_iter().next() else { return Ok(()) };
        let (windows, post) = (self.windows.clone(), host.poster(NO_WINDOW));
        let observer = ax::Observer::new(finder.pid, move |element, _| {
            windows.lock().unwrap_or_else(PoisonError::into_inner).push(element);
            post("window", Value::Null);
        })?;
        observer.add(None, "AXWindowCreated")?;
        self.observer = Some(observer);
        Ok(())
    }

    /// Finder names a window shortly after it appears.
    fn check_windows(&mut self, host: &dyn Host) {
        let title = file_meta::display_name(&local_downloads());
        let mut opened = None;
        self.untitled.retain(|(since, window)| {
            let shown = window.string("AXTitle").unwrap_or_default();
            if shown == title || shown == "Downloads" {
                opened = Some(window.clone());
            }
            shown.is_empty() && since.elapsed() < TITLE_WAIT
        });
        if !self.untitled.is_empty() {
            host.wake_after(NO_WINDOW, Duration::from_millis(100), 0);
        }
        if opened.is_some() {
            self.window = opened;
            self.step(Event::Window);
        }
    }

    fn step(&mut self, event: Event) {
        for effect in self.guard.step(Instant::now(), event) {
            match effect {
                Effect::CloseWindow => {
                    let closed = self
                        .window
                        .take()
                        .map(|window| window.element("AXCloseButton").and_then(|button| button.perform("AXPress")));
                    if let Some(Err(error)) = closed {
                        log::error(format_args!("the AirDrop window did not close: {error}"));
                    }
                }
                Effect::Return(pid) => {
                    if let Err(error) = apps::activate(pid) {
                        log::error(format_args!("the previous app did not return: {error:#}"));
                    }
                }
            }
        }
    }
}

impl Feature for NoFinderWindow {
    fn id(&self) -> FeatureId {
        NO_WINDOW
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        host.unwatch(NO_WINDOW);
        self.guard = Guard {
            other: apps::frontmost().filter(|app| app.bundle != FINDER).map(|app| app.pid),
            ..Guard::default()
        };
        self.known = known_files(&[local_downloads()]);
        host.watch(NO_WINDOW, local_downloads());
        self.observe(host)
    }

    fn disable(&mut self, _host: &dyn Host) -> Result<()> {
        *self = Self::default();
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        match signal {
            Signal::PathChanged { path } => {
                if let Some(item) = received(&self.known, path) {
                    // One arrival reports several changes.
                    self.known.extend(known_files(&[local_downloads()]));
                    log::info(format_args!("AirDrop put {} in Downloads", name(&item)));
                    self.step(Event::Received);
                }
            }
            Signal::AppActivated { bundle, .. } if bundle == FINDER => self.step(Event::FinderActive),
            Signal::AppActivated { pid, .. } => self.step(Event::OtherActive(*pid)),
            Signal::AppLaunched { bundle, .. } if bundle == FINDER => self.observe(host)?,
            Signal::Custom { name: "window", .. } => {
                let windows = std::mem::take(&mut *self.windows.lock().unwrap_or_else(PoisonError::into_inner));
                self.untitled.extend(windows.into_iter().map(|window| (Instant::now(), window)));
                self.check_windows(host);
            }
            Signal::Timer { .. } => self.check_windows(host),
            _ => {}
        }
        Ok(())
    }

    fn run(&mut self, invocation: &Invocation, _host: &dyn Host) -> Result<Output> {
        state_reply(invocation).unwrap_or_else(|| Ok(said("on")))
    }
}

/// A copy of the interface to search. Children follow their parent.
#[derive(Debug, Default, PartialEq)]
struct Node {
    texts: Vec<String>,
    pressable: bool,
    parent: Option<usize>,
}

fn mentions_airdrop(nodes: &[Node]) -> bool {
    nodes.iter().any(|node| node.texts.iter().any(|text| text.contains("AirDrop")))
}

/// The device: an exact name wins over a partial one, and a press goes to the closest button
/// around it. Without a button the element itself is returned, to be clicked.
fn find_target(nodes: &[Node], device: &str) -> Option<(usize, bool)> {
    let device = device.to_lowercase();
    let matching = |test: &dyn Fn(&str) -> bool| {
        nodes.iter().rposition(|node| node.texts.iter().any(|text| test(&text.trim().to_lowercase())))
    };
    let found = matching(&|text| text == device).or_else(|| matching(&|text| text.contains(&device)))?;
    let mut at = Some(found);
    while let Some(index) = at {
        if nodes[index].pressable {
            return Some((index, true));
        }
        at = nodes[index].parent;
    }
    Some((found, false))
}

/// Parts of ordinary windows that mention AirDrop, such as the Finder sidebar.
const SKIPPED: [&str; 6] = ["AXSplitGroup", "AXOutline", "AXToolbar", "AXMenuBar", "AXMenu", "AXWebArea"];
const NODE_LIMIT: usize = 500;

fn scan(root: ax::Element) -> (Vec<ax::Element>, Vec<Node>) {
    let (mut elements, mut nodes) = (vec![root], vec![Node::default()]);
    let mut index = 0;
    while index < elements.len() {
        let element = elements[index].clone();
        let texts =
            ["AXTitle", "AXDescription", "AXValue", "AXIdentifier"].iter().filter_map(|key| element.string(key).ok());
        nodes[index].texts = texts.filter(|text| !text.is_empty()).collect();
        // Every window can be raised, but only a real control can be pressed.
        nodes[index].pressable =
            element.actions().is_ok_and(|actions| actions.iter().any(|action| action == "AXPress"));
        for child in element.elements("AXChildren").unwrap_or_default() {
            let skipped = child.string("AXRole").is_ok_and(|role| SKIPPED.contains(&role.as_str()));
            if !skipped && elements.len() < NODE_LIMIT {
                elements.push(child);
                nodes.push(Node { parent: Some(index), ..Node::default() });
            }
        }
        index += 1;
    }
    (elements, nodes)
}

#[derive(Default)]
pub struct AutoTarget {
    observer: Option<ax::Observer>,
    /// Raised to stop searches that a newer event replaced.
    turn: Arc<AtomicU64>,
    busy: Arc<AtomicBool>,
}

const TARGET: FeatureId = FeatureId::AirdropAutoTarget;
const AIRDROP_APP: &str = "com.apple.Sharing.AirDropUI";
const DIALOG_WAIT: Duration = Duration::from_secs(3);
const DEVICE_WAIT: Duration = Duration::from_secs(60);
const SEARCH_PAUSE: Duration = Duration::from_millis(400);

/// Windows and sheets that can hold the dialog.
fn dialogs(pid: i32) -> Vec<ax::Element> {
    let helpers = apps::find(AIRDROP_APP).into_iter().map(|app| app.pid);
    let windows =
        std::iter::once(pid).chain(helpers).flat_map(|pid| ax::Element::app(pid).windows().unwrap_or_default());
    windows
        .flat_map(|window| {
            let sheets = window.elements("AXChildren").unwrap_or_default();
            let sheets: Vec<_> =
                sheets.into_iter().filter(|child| child.string("AXRole").as_deref() == Ok("AXSheet")).collect();
            if sheets.is_empty() { vec![window] } else { sheets }
        })
        .collect()
}

/// Waits for the dialog and then for the device, which can take a while to appear.
fn search(pid: i32, device: &str, current: &dyn Fn() -> bool) -> Result<bool> {
    let started = Instant::now();
    let mut seen = false;
    while current() && started.elapsed() < if seen { DEVICE_WAIT } else { DIALOG_WAIT } {
        let mut open = false;
        for dialog in dialogs(pid) {
            let (elements, nodes) = scan(dialog);
            if !mentions_airdrop(&nodes) {
                continue;
            }
            open = true;
            let Some((index, pressable)) = find_target(&nodes, device) else { continue };
            if pressable && elements[index].perform("AXPress").is_ok() {
                return Ok(true);
            }
            let at = elements[index].frame()?.center();
            synth::post(&[Synth::Click { button: MouseButton::Left, at, mods: Mods::default() }]);
            return Ok(true);
        }
        if seen && !open {
            return Ok(false);
        }
        seen |= open;
        // Until the dialog shows, each look reads a whole window of some other app.
        std::thread::sleep(if seen { SEARCH_PAUSE } else { SEARCH_PAUSE * 2 });
    }
    Ok(false)
}

impl AutoTarget {
    fn observe(&mut self, pid: i32, host: &dyn Host) {
        self.observer = None;
        let post = host.poster(TARGET);
        let observer = ax::Observer::new(pid, move |_, _| post("dialog", pid.into()));
        // Some apps answer no accessibility requests; there is nothing to pick in those.
        let Ok(observer) = observer else { return };
        let added = ["AXWindowCreated", "AXSheetCreated"].map(|event| observer.add(None, event).is_ok());
        self.observer = added.contains(&true).then_some(observer);
    }

    fn start_search(&self, pid: i32, device: String) {
        let (turn, busy) = (self.turn.clone(), self.busy.clone());
        // Showing the dialog causes several events; the first search covers them all.
        if busy.swap(true, Ordering::AcqRel) {
            return;
        }
        let mine = turn.load(Ordering::Acquire);
        jobs::background(move || {
            let result = search(pid, &device, &|| turn.load(Ordering::Acquire) == mine);
            if result.as_ref().is_ok_and(|picked| *picked) {
                // The dialog stays open while sending. Do not press the device again.
                std::thread::sleep(DIALOG_WAIT);
            }
            busy.store(false, Ordering::Release);
            if let Err(error) = result {
                log::error(format_args!("the AirDrop target was not picked: {error:#}"));
            }
        });
    }
}

impl Feature for AutoTarget {
    fn id(&self) -> FeatureId {
        TARGET
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        if text(&host.options(TARGET), "device").is_none() {
            bail!("Enter the name of the device first");
        }
        self.turn.fetch_add(1, Ordering::AcqRel);
        if let Some(app) = apps::frontmost() {
            self.observe(app.pid, host);
        }
        Ok(())
    }

    fn disable(&mut self, _host: &dyn Host) -> Result<()> {
        self.turn.fetch_add(1, Ordering::AcqRel);
        self.observer = None;
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        let pid = match signal {
            Signal::AppActivated { bundle, pid } => {
                self.observe(*pid, host);
                // Our own dialog, or the system's, may already be open by now.
                if *pid != std::process::id() as i32 && bundle != AIRDROP_APP {
                    return Ok(());
                }
                *pid
            }
            Signal::Custom { name: "dialog", data } => match data.as_i64().and_then(|pid| i32::try_from(pid).ok()) {
                Some(pid) => pid,
                None => return Ok(()),
            },
            _ => return Ok(()),
        };
        if let Some(device) = text(&host.options(TARGET), "device") {
            self.start_search(pid, device.to_owned());
        }
        Ok(())
    }

    fn run(&mut self, invocation: &Invocation, _host: &dyn Host) -> Result<Output> {
        state_reply(invocation).unwrap_or_else(|| Ok(said("on")))
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![option("device", "Device name", Control::Text { default: String::new() })]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::Scratch;

    fn run(events: &[(u64, Event)]) -> Vec<(u64, Effect)> {
        let start = Instant::now() + Duration::from_secs(60);
        let mut guard = Guard::default();
        events
            .iter()
            .flat_map(|(at, event)| {
                guard.step(start + Duration::from_secs(*at), *event).into_iter().map(|effect| (*at, effect))
            })
            .collect()
    }

    #[test]
    fn a_window_from_airdrop_closes_and_the_app_in_use_returns() {
        let events =
            [(0, Event::OtherActive(7)), (10, Event::Received), (11, Event::FinderActive), (11, Event::Window)];
        assert_eq!(run(&events), [(11, Effect::Return(7)), (11, Effect::CloseWindow)]);
        let early = [(0, Event::OtherActive(7)), (10, Event::Window), (11, Event::Received)];
        assert_eq!(run(&early), [(11, Effect::CloseWindow)]);
    }

    #[test]
    fn windows_the_user_opens_stay() {
        let late = [(0, Event::Received), (10, Event::FinderActive), (10, Event::Window)];
        assert!(run(&late).is_empty());
        let before = [(0, Event::Window), (10, Event::Received)];
        assert!(run(&before).is_empty());
        let in_finder = [(0, Event::Received), (1, Event::FinderActive)];
        assert!(run(&in_finder).is_empty());
    }

    #[test]
    fn airdrop_files_are_told_from_downloads_and_mail() -> Result<()> {
        let scratch = Scratch::new();
        let file = |name: &str, attributes: &[(&str, &str)]| -> Result<PathBuf> {
            let path = scratch.file(name, "x");
            for (key, value) in attributes {
                file_meta::set_xattr(&path, key, value.as_bytes())?;
            }
            Ok(path)
        };
        const SENDER: &str = "com.apple.metadata:kMDItemOriginSenderDisplayName";
        assert!(came_by_airdrop(&file("a", &[("com.apple.quarantine", "0081;66000000;sharingd;ID")])?));
        assert!(came_by_airdrop(&file("b", &[(SENDER, "Phone")])?));
        assert!(!came_by_airdrop(&file("c", &[("com.apple.quarantine", "0081;66000000;Safari;ID"), (SENDER, "x")])?));
        assert!(!came_by_airdrop(&file("d", &[(SENDER, "x"), ("com.apple.metadata:kMDItemOriginMessageID", "1")])?));
        assert!(!came_by_airdrop(&file("e", &[])?));
        Ok(())
    }

    fn node(text: &str, pressable: bool, parent: Option<usize>) -> Node {
        Node { texts: vec![text.to_owned()], pressable, parent }
    }

    #[test]
    fn the_exact_device_is_pressed_through_its_button() {
        let nodes = [
            node("AirDrop", false, None),
            node("", true, Some(0)),
            node("Anna's iPhone 15", false, Some(1)),
            node("", true, Some(0)),
            node("Anna's iPhone", false, Some(3)),
            node("Plain", false, Some(0)),
        ];
        assert!(mentions_airdrop(&nodes));
        assert_eq!(find_target(&nodes, "anna's iphone"), Some((3, true)));
        assert_eq!(find_target(&nodes, "iPhone 15"), Some((1, true)));
        assert_eq!(find_target(&nodes, "plain"), Some((5, false)));
        assert_eq!(find_target(&nodes, "Bob"), None);
    }
}
