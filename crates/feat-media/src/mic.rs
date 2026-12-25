//! Microphone mute: by hand with a menu bar icon, and by itself while typing.

use crate::{
    levels,
    options::{self, Request, on_off},
    state::StateFile,
};
use anyhow::{Context, Result};
use nitfix_core::{
    Feature, FeatureId, FilterSlot, Host, Input, InputFilter, Invocation, Output, Signal, Verdict, settings::OptionSpec,
};
use nitfix_platform::{
    audio::{self, Device, Direction},
    log, process, result_panel,
};
use serde_json::{Value, json};
use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

const TYPED: &str = "typed";
const TIMER: u64 = 1;
/// How long after the last key the microphone comes back.
const PAUSE: Duration = Duration::from_millis(900);
const KEY_INTERVAL: Duration = Duration::from_millis(150);

/// Mute that typing caused. It is not a mute the user asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Typing {
    Quiet,
    Muted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Key {
        in_use: bool,
        muted: bool,
    },
    /// No key for a while, or the feature stops.
    Pause,
    /// The user muted the microphone with the action.
    Claimed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Effect {
    None,
    Mute,
    Wait,
    Unmute,
}

fn step(state: Typing, event: Event) -> (Typing, Effect) {
    match (state, event) {
        (Typing::Quiet, Event::Key { in_use: true, muted: false }) => (Typing::Muted, Effect::Mute),
        (Typing::Muted, Event::Key { .. }) => (Typing::Muted, Effect::Wait),
        (Typing::Muted, Event::Pause) => (Typing::Quiet, Effect::Unmute),
        (Typing::Quiet, _) | (Typing::Muted, Event::Claimed) => (Typing::Quiet, Effect::None),
    }
}

struct Shared {
    typing: Typing,
    /// The device typing muted.
    device: String,
    /// The latest state the user asked for that is not done yet.
    wanted: Option<bool>,
    working: bool,
    look: Look,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Look {
    icon: String,
    sounds: bool,
    indicator: bool,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared {
    typing: Typing::Quiet,
    device: String::new(),
    wanted: None,
    working: false,
    look: Look { icon: String::new(), sounds: false, indicator: false },
});

fn shared() -> MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Names the device that is muted because of typing, for the next launch after a crash.
fn marker() -> StateFile {
    StateFile::new("mute-mic-while-typing")
}

pub fn restore_after_crash() {
    if marker().read().is_none() {
        return;
    }
    let started = std::thread::Builder::new().name("nitfix-mic".into()).spawn(|| {
        let _shared = shared();
        if let Err(error) = unmute_marked() {
            log::error(format_args!("the microphone could not be unmuted: {error:#}"));
        }
    });
    if let Err(error) = started {
        log::error(format_args!("{error}"));
    }
}

/// Unmutes the marked device. The mark stays while the device is not connected.
fn unmute_marked() -> Result<()> {
    let Some(mark) = marker().read() else { return Ok(()) };
    let uid = mark.get("device").and_then(Value::as_str).unwrap_or_default();
    if let Some(device) = Device::find(uid) {
        levels::set_muted(&device, Direction::Input, false)?;
        marker().clear()?;
    }
    Ok(())
}

impl Shared {
    fn apply(&mut self, event: Event) -> Result<Effect> {
        let (next, effect) = step(self.typing, event);
        match effect {
            Effect::Mute => {
                let device = audio::default_device(Direction::Input).context("There is no microphone")?;
                marker().write(&json!({ "device": device.uid }))?;
                if let Err(error) = levels::set_muted(&device, Direction::Input, true) {
                    marker().clear()?;
                    return Err(error);
                }
                self.device = device.uid;
            }
            Effect::Unmute => {
                self.typing = next;
                unmute_marked()?;
            }
            Effect::None if self.typing != next => marker().clear()?,
            Effect::None | Effect::Wait => {}
        }
        self.typing = next;
        Ok(effect)
    }

    /// The state the user knows about.
    fn muted(&self, device: &Device) -> bool {
        let by_typing = self.typing == Typing::Muted && self.device == device.uid;
        self.wanted.unwrap_or_else(|| !by_typing && levels::is_muted(device, Direction::Input))
    }
}

pub struct MuteWhileTyping;

struct KeyFilter {
    post: Box<dyn Fn(&'static str, Value) + Send + Sync>,
    last: Option<Instant>,
}

impl InputFilter for KeyFilter {
    fn on_input(&mut self, input: &Input, _: Option<&str>) -> Verdict {
        if let Input::KeyDown(event) = input
            && !event.mods.command
            && !event.mods.control
            && self.last.is_none_or(|last| last.elapsed() >= KEY_INTERVAL)
        {
            self.last = Some(Instant::now());
            (self.post)(TYPED, Value::Null);
        }
        Verdict::Pass
    }
}

impl Feature for MuteWhileTyping {
    fn id(&self) -> FeatureId {
        FeatureId::MuteMicWhileTyping
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        shared().apply(Event::Pause)?;
        unmute_marked()?;
        host.add_filter(
            self.id(),
            FilterSlot::Normal,
            Box::new(KeyFilter { post: host.poster(self.id()), last: None }),
        );
        Ok(())
    }

    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        shared().apply(Event::Pause).map(drop)
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        let mut shared = shared();
        let event = match signal {
            Signal::Custom { name: TYPED, .. } if shared.typing == Typing::Muted => {
                Event::Key { in_use: true, muted: true }
            }
            Signal::Custom { name: TYPED, .. } => {
                let Some(device) =
                    audio::microphone_in_use().then(|| audio::default_device(Direction::Input)).flatten()
                else {
                    return Ok(());
                };
                Event::Key { in_use: true, muted: shared.muted(&device) }
            }
            Signal::Timer { token: TIMER } => Event::Pause,
            _ => return Ok(()),
        };
        if matches!(shared.apply(event)?, Effect::Mute | Effect::Wait) {
            host.wake_after(self.id(), PAUSE, TIMER);
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct ToggleMic {
    watch: Option<audio::Watch>,
}

impl ToggleMic {
    fn follow(&mut self, host: &dyn Host) -> Result<()> {
        let saved = host.options(self.id());
        shared().look = Look {
            icon: options::text(&saved, "menu-bar-icon", "never").to_owned(),
            sounds: options::flag(&saved, "sound-effects", false),
            indicator: options::flag(&saved, "indicator", true),
        };
        if self.watch.is_none() {
            self.watch = Some(audio::watch_default(Direction::Input, refresh_icon)?);
        }
        Ok(())
    }
}

impl Feature for ToggleMic {
    fn id(&self) -> FeatureId {
        FeatureId::ToggleMicMute
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        self.follow(host)?;
        refresh_icon();
        Ok(())
    }

    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        self.watch = None;
        result_panel::hide_icon();
        Ok(())
    }

    /// "on" means the microphone is muted.
    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        let request = Request::read(&invocation.args)?;
        if request != Request::Get {
            self.follow(host)?;
        }
        ask(request).map(on_off)
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![
            options::choice(
                "menu-bar-icon",
                "Show in the menu bar",
                "never",
                &[("never", "Never"), ("muted", "While muted"), ("unmuted", "While not muted"), ("always", "Always")],
            ),
            options::switch("sound-effects", "Play a sound", false),
            options::switch("indicator", "Show a message on the screen", true),
        ]
    }
}

/// Starts the change on a worker thread, because a wireless device can take a while. A newer
/// request replaces one that has not begun.
fn ask(request: Request) -> Result<bool> {
    let mut shared = shared();
    let device = audio::default_device(Direction::Input).context("There is no microphone")?;
    let now = shared.muted(&device);
    let Some(target) = request.target(now) else { return Ok(now) };
    shared.wanted = Some(target);
    if !shared.working {
        std::thread::Builder::new().name("nitfix-mic".into()).spawn(work)?;
        shared.working = true;
    }
    Ok(target)
}

fn work() {
    loop {
        let target = {
            let mut shared = shared();
            shared.working = shared.wanted.is_some();
            shared.wanted
        };
        let Some(target) = target else { break };
        let done = change(target);
        let look = {
            let mut shared = shared();
            // A request that came meanwhile stays and is done next.
            if shared.wanted == Some(target) {
                shared.wanted = None;
            }
            shared.look.clone()
        };
        match done {
            Ok(()) => announce(&look, target),
            Err(error) => {
                log::error(format_args!("microphone: {error:#}"));
                result_panel::show_message("exclamationmark.triangle", &format!("{error:#}"));
            }
        }
    }
    refresh_icon();
}

fn change(target: bool) -> Result<()> {
    let device = audio::default_device(Direction::Input).context("There is no microphone")?;
    shared().apply(if target { Event::Claimed } else { Event::Pause })?;
    levels::set_muted(&device, Direction::Input, target)
}

fn announce(look: &Look, muted: bool) {
    if look.indicator {
        let (icon, text) = if muted { ("mic.slash.fill", "Microphone muted") } else { ("mic.fill", "Microphone on") };
        result_panel::show_message(icon, text);
    }
    if look.sounds {
        let sound = if muted { "/System/Library/Sounds/Bottle.aiff" } else { "/System/Library/Sounds/Tink.aiff" };
        if let Err(error) = process::run("/usr/bin/afplay", &[sound], Duration::from_secs(5)) {
            log::error(format_args!("sound effect: {error:#}"));
        }
    }
}

fn refresh_icon() {
    let (wish, muted) = {
        let shared = shared();
        let device = audio::default_device(Direction::Input);
        (shared.look.icon.clone(), device.map(|device| shared.muted(&device)))
    };
    match muted.filter(|muted| icon_shows(&wish, *muted)) {
        Some(muted) => {
            let (icon, label) =
                if muted { ("mic.slash.fill", "Microphone is muted") } else { ("mic.fill", "Microphone is on") };
            result_panel::show_icon(icon, label, || {
                if let Err(error) = ask(Request::Toggle) {
                    result_panel::show_message("exclamationmark.triangle", &format!("{error:#}"));
                }
            });
        }
        None => result_panel::hide_icon(),
    }
}

fn icon_shows(wish: &str, muted: bool) -> bool {
    match wish {
        "always" => true,
        "muted" => muted,
        "unmuted" => !muted,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(events: &[Event]) -> Vec<Effect> {
        let mut state = Typing::Quiet;
        events
            .iter()
            .map(|event| {
                let (next, effect) = step(state, *event);
                state = next;
                effect
            })
            .collect()
    }

    const KEY: Event = Event::Key { in_use: true, muted: false };

    #[test]
    fn typing_mutes_once_and_the_pause_unmutes() {
        assert_eq!(
            play(&[KEY, KEY, Event::Pause, Event::Pause]),
            [Effect::Mute, Effect::Wait, Effect::Unmute, Effect::None]
        );
    }

    #[test]
    fn an_idle_or_muted_microphone_is_left_alone() {
        let keys = [Event::Key { in_use: false, muted: false }, Event::Key { in_use: true, muted: true }, Event::Pause];
        assert_eq!(play(&keys), [Effect::None; 3]);
    }

    #[test]
    fn a_mute_by_hand_outlives_the_typing() {
        assert_eq!(play(&[KEY, Event::Claimed, Event::Pause]), [Effect::Mute, Effect::None, Effect::None]);
    }

    #[test]
    fn the_icon_follows_the_wish() {
        assert!(icon_shows("always", false) && icon_shows("muted", true) && icon_shows("unmuted", false));
        assert!(!icon_shows("muted", false) && !icon_shows("unmuted", true) && !icon_shows("never", true));
    }

    #[test]
    fn shortcuts_are_not_typing() {
        use nitfix_core::{Key, KeyEvent, Mods};
        use std::sync::{
            Arc,
            atomic::{AtomicU32, Ordering},
        };
        let count = Arc::new(AtomicU32::new(0));
        let seen = count.clone();
        let post = Box::new(move |_, _| {
            seen.fetch_add(1, Ordering::Relaxed);
        });
        let mut filter = KeyFilter { post, last: None };
        let mut press = |mods| filter.on_input(&Input::KeyDown(KeyEvent { key: Key(0), mods, repeat: false }), None);
        press(Mods { command: true, ..Mods::default() });
        assert_eq!(count.load(Ordering::Relaxed), 0);
        assert_eq!(press(Mods::default()), Verdict::Pass);
        press(Mods::default());
        assert_eq!(count.load(Ordering::Relaxed), 1);
    }
}
