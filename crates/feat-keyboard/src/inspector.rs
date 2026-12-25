//! Shows who reacts to a key combination. macOS does not tell which app registered a shortcut,
//! so owners are inferred: an app that owns one gets messages at the moment of the press.

use crate::{
    combos,
    util::{self, Request},
};
use anyhow::Result;
use nitfix_core::{
    Feature, FeatureId, FilterSlot, Host, Invocation, Key, KeyEvent, Mods, Output, Signal, settings::Hotkey,
};
use nitfix_platform::{
    apps::{self, App},
    finder, hotkeys, pasteboard, symbolic_hotkeys,
};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::mpsc::{self, RecvTimeoutError, Sender},
    time::Duration,
};

const SAMPLE: Duration = Duration::from_millis(100);
/// Samples between the press and the verdict, and the length of each comparison before it.
const WINDOW: usize = 2;
const HISTORY: usize = 20;
const TIME_LIMIT: Duration = Duration::from_secs(300);

const NOTES: [&str; 4] = [
    "Apps are found by what they do right after the press, so an app that was busy anyway can appear by mistake.",
    "The active app gets every key, so its own shortcuts are not listed.",
    "A shortcut that another app takes before Nitfix sees it, or a double tap of a modifier, cannot be found.",
    "Apps opened after Detect are not included. Wait a moment between presses.",
];

/// Names of system shortcuts by identifier.
fn system_name(id: i32) -> String {
    let name = match id {
        7 => "Move focus to the menu bar",
        8 => "Move focus to the Dock",
        9 => "Move focus to the active or next window",
        10 => "Move focus to the window toolbar",
        11 => "Move focus to the floating window",
        12 => "Turn keyboard access on or off",
        13 => "Change the way Tab moves focus",
        15 => "Turn zoom on or off",
        17 => "Zoom in",
        19 => "Zoom out",
        21 => "Invert colors",
        23 => "Turn image smoothing on or off",
        25 => "Increase contrast",
        26 => "Decrease contrast",
        27 => "Move focus to the next window",
        28 => "Save picture of screen as a file",
        29 => "Copy picture of screen to the clipboard",
        30 => "Save picture of selected area as a file",
        31 => "Copy picture of selected area to the clipboard",
        32 | 34 => "Mission Control",
        33 | 35 => "Application windows",
        36 | 37 => "Show Desktop",
        52 => "Turn Dock hiding on or off",
        57 => "Move focus to the status menus",
        59 => "Turn VoiceOver on or off",
        60 => "Select the previous input source",
        61 => "Select the next source in the Input menu",
        64 => "Show Spotlight search",
        65 => "Show Finder search window",
        79 | 80 => "Move left a space",
        81 | 82 => "Move right a space",
        98 => "Show Help menu",
        118..=133 => return format!("Switch to Desktop {}", id - 117),
        160 => "Show Apps",
        162 => "Show Accessibility controls",
        163 => "Show Notification Center",
        175 => "Turn Do Not Disturb on or off",
        184 => "Screenshot and recording options",
        190 => "Quick Note",
        222 => "Turn Stage Manager on or off",
        233..=258 => "Move or tile a window",
        260 => "Game Overlay",
        261 | 263 => "Siri",
        264 => "Clipboard history",
        1 => "Switch to the next app",
        2 => "Switch to the previous app",
        _ => return format!("A macOS shortcut (number {id})"),
    };
    name.into()
}

fn system_names(enabled: &[(i32, Hotkey)], pressed: Hotkey) -> Vec<String> {
    // macOS stores a second identifier with Shift for some, which slows the animation.
    let mut names: Vec<String> =
        enabled.iter().filter(|(_, hotkey)| *hotkey == pressed).map(|(id, _)| system_name(*id)).collect();
    names.dedup();
    names
}

/// Typing is not a shortcut. Keys such as F11 are, also without modifiers.
fn is_combination(event: &KeyEvent) -> bool {
    let Mods { command, control, option, .. } = event.mods;
    let types_nothing = matches!(event.key.0, 64 | 79 | 80 | 90 | 96..=101 | 103..=107 | 109 | 111 | 113 | 118 | 120 | 122 | 160 | 176 | 177..=179);
    !event.repeat && (command || control || option || types_nothing)
}

/// True when more messages came right after the press than in any stretch of that length before.
fn reacted(before: &VecDeque<i32>, after: i32) -> bool {
    let Some(last) = before.back() else { return false };
    let usual = before.iter().zip(before.iter().skip(WINDOW)).map(|(from, to)| to - from).max().unwrap_or(0);
    after - last > usual.max(0)
}

struct Candidate {
    app: App,
    counts: VecDeque<i32>,
}

/// Apple's agents react to everything, and their shortcuts are in the system's own list.
fn is_candidate(app: &App) -> bool {
    app.pid != std::process::id() as i32 && (app.regular || !app.bundle.starts_with("com.apple."))
}

fn describe_app(app: &App, evidence: &str) -> Value {
    json!({"name": app.name, "bundle": app.bundle, "path": app.path, "evidence": evidence})
}

/// Processes that see every key press come first, then those that reacted.
fn owners(candidates: &[Candidate], front: Option<i32>) -> Vec<Value> {
    let running = apps::running();
    let listeners = symbolic_hotkeys::key_listeners();
    let mut found: Vec<Value> = listeners
        .iter()
        .filter_map(|pid| match running.iter().find(|app| app.pid == *pid) {
            Some(app) => Some(describe_app(app, "tap")),
            None => {
                let path = symbolic_hotkeys::executable(*pid)?;
                let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
                Some(json!({"name": name, "bundle": "", "path": path, "evidence": "tap"}))
            }
        })
        .collect();
    let likely = candidates.iter().filter(|candidate| {
        let pid = candidate.app.pid;
        Some(pid) != front
            && !listeners.contains(&pid)
            && symbolic_hotkeys::messages(pid).is_some_and(|after| reacted(&candidate.counts, after))
    });
    found.extend(likely.map(|candidate| describe_app(&candidate.app, "likely")));
    found
}

fn inspect(candidates: &[Candidate], pressed: Hotkey) -> Result<Value> {
    let front = apps::frontmost();
    let found = owners(candidates, front.as_ref().map(|app| app.pid));
    let system = system_names(&symbolic_hotkeys::enabled()?, pressed);
    Ok(json!({
        "combo": util::describe(pressed),
        "key": pressed.key,
        "mods": pressed.mods,
        "system": system,
        "apps": found,
        "front": front.map(|app| describe_app(&app, "front")),
        "notes": NOTES,
    }))
}

/// Samples until the sender is dropped.
fn detect(presses: &mpsc::Receiver<Hotkey>, report: &dyn Fn(&'static str, Value)) -> Result<()> {
    let candidate = |app| Candidate { app, counts: VecDeque::with_capacity(HISTORY) };
    let mut candidates: Vec<Candidate> = apps::running().into_iter().filter(is_candidate).map(candidate).collect();
    loop {
        match presses.recv_timeout(SAMPLE) {
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Err(RecvTimeoutError::Timeout) => {}
            Ok(pressed) => {
                std::thread::sleep(SAMPLE * WINDOW as u32 - Duration::from_millis(20));
                report("result", inspect(&candidates, pressed)?);
                candidates.iter_mut().for_each(|candidate| candidate.counts.clear());
            }
        }
        for candidate in &mut candidates {
            if let Some(count) = symbolic_hotkeys::messages(candidate.app.pid) {
                if candidate.counts.len() == HISTORY {
                    candidate.counts.pop_front();
                }
                candidate.counts.push_back(count);
            }
        }
    }
}

#[derive(Default)]
pub struct Inspector {
    presses: Option<Sender<Hotkey>>,
    /// Tells timers of an earlier session apart.
    session: u64,
    result: Value,
}

impl Inspector {
    fn start(&mut self, host: &dyn Host) -> Result<()> {
        let (sender, receiver) = mpsc::channel();
        let post = host.poster(self.id());
        util::background("shortcut-inspector", move || detect(&receiver, &post))?;
        let presses = sender.clone();
        let filter = combos::listen(self.id(), move |event| {
            if is_combination(event) {
                // The detector is gone only after an error it has logged.
                let _ = presses.send(Hotkey { key: event.key, mods: event.mods });
            }
        });
        host.add_filter(self.id(), FilterSlot::Early, filter);
        self.presses = Some(sender);
        self.result = Value::Null;
        self.session += 1;
        host.wake_after(self.id(), TIME_LIMIT, self.session);
        Ok(())
    }

    fn stop(&mut self, host: &dyn Host) {
        host.remove_filters(self.id());
        combos::forget(self.id());
        self.presses = None;
    }
}

/// Registering a shortcut twice fails only inside the same app.
fn is_own(result: &Value) -> bool {
    let pressed = Hotkey {
        key: Key(result["key"].as_u64().and_then(|key| u16::try_from(key).ok()).unwrap_or(u16::MAX)),
        mods: serde_json::from_value(result["mods"].clone()).unwrap_or_default(),
    };
    hotkeys::register(pressed, || {}).is_err_and(|error| error.to_string().contains("already in use"))
}

impl Feature for Inspector {
    fn id(&self) -> FeatureId {
        FeatureId::ShortcutInspector
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        self.stop(host);
        Ok(())
    }

    fn disable(&mut self, host: &dyn Host) -> Result<()> {
        self.stop(host);
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        match signal {
            Signal::Custom { name: "result", data } if self.presses.is_some() => {
                self.result = data.clone();
                self.result["own"] = is_own(data).into();
            }
            Signal::Timer { token } if *token == self.session => self.stop(host),
            _ => {}
        }
        Ok(())
    }

    /// `state` starts and stops detection. `{"result": true}` answers the last finding as JSON,
    /// or `null` before the first press. `{"reveal": path}` and `{"copy": text}` serve its rows.
    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        let args = &invocation.args;
        if util::flag(args, "result", false) {
            return Ok(util::say(self.result.to_string()));
        }
        if let Some(path) = args.get("reveal").and_then(Value::as_str) {
            let path = PathBuf::from(path);
            util::background("reveal", move || finder::reveal(&[path]))?;
            return Ok(Output::default());
        }
        if let Some(text) = args.get("copy").and_then(Value::as_str) {
            pasteboard::set_text(text)?;
            return Ok(Output::default());
        }
        let on = self.presses.is_some();
        match util::request(invocation, on)? {
            Request::Set(true) if !on => self.start(host)?,
            Request::Set(false) => self.stop(host),
            _ => {}
        }
        Ok(util::on_off(self.presses.is_some()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMAND: Mods = Mods { command: true, shift: false, option: false, control: false, function: false };

    #[test]
    fn a_quiet_app_that_gets_messages_reacted_and_a_busy_one_did_not() {
        assert!(reacted(&VecDeque::from(vec![7; 10]), 9));
        assert!(!reacted(&VecDeque::from(vec![7; 10]), 7));
        let busy: VecDeque<i32> = (0..10).map(|step| step * 30).collect();
        assert!(!reacted(&busy, 270 + 60));
        assert!(reacted(&busy, 270 + 61));
        assert!(!reacted(&VecDeque::new(), 5));
    }

    #[test]
    fn typing_is_ignored_but_f_keys_count() {
        let event = |key, mods, repeat| KeyEvent { key: Key(key), mods, repeat };
        let shift = Mods { shift: true, ..Mods::default() };
        assert!(is_combination(&event(0, COMMAND, false)));
        assert!(!is_combination(&event(0, COMMAND, true)));
        assert!(!is_combination(&event(0, shift, false)));
        assert!(!is_combination(&event(0, Mods::default(), false)));
        assert!(is_combination(&event(103, Mods::default(), false)));
    }

    #[test]
    fn every_system_shortcut_with_the_same_keys_is_named() {
        let space = Hotkey { key: Key(49), mods: COMMAND };
        let other = Hotkey { key: Key(48), mods: COMMAND };
        let enabled = [(60, space), (64, space), (65, other), (399, space)];
        let names = system_names(&enabled, space);
        assert_eq!(
            names,
            ["Select the previous input source", "Show Spotlight search", "A macOS shortcut (number 399)"]
        );
        assert_eq!(system_name(119), "Switch to Desktop 2");
    }
}
