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

/// The devices that are muted because of typing, in a file that outlives a crash. A device that is
/// disconnected while muted stays here until it is back.
struct Marks(StateFile);

fn marks() -> Marks {
    Marks(StateFile::new("mute-mic-while-typing"))
}

impl Marks {
    fn read(&self) -> Vec<String> {
        self.0.read().and_then(|mark| serde_json::from_value(mark.get("devices")?.clone()).ok()).unwrap_or_default()
    }

    fn write(&self, devices: &[String]) -> Result<()> {
        if devices.is_empty() { self.0.clear() } else { self.0.write(&json!({ "devices": devices })) }
    }

    fn add(&self, uid: &str) -> Result<()> {
        let mut devices = self.read();
        if !devices.iter().any(|device| device == uid) {
            devices.push(uid.to_owned());
        }
        self.write(&devices)
    }

    /// The device is no longer muted because of typing.
    fn forget(&self, uid: &str) -> Result<()> {
        let mut devices = self.read();
        devices.retain(|device| device != uid);
        self.write(&devices)
    }

    /// Unmutes every device but `except`. `unmute` returns false for a device that is not connected.
    fn unmute(&self, except: Option<&str>, mut unmute: impl FnMut(&str) -> Result<bool>) -> Result<()> {
        let before = self.read();
        let mut left = before.clone();
        let mut problem = None;
        left.retain(|uid| {
            except == Some(uid.as_str())
                || !unmute(uid).unwrap_or_else(|error| {
                    problem.get_or_insert(error);
                    false
                })
        });
        if left != before {
            self.write(&left)?;
        }
        problem.map_or(Ok(()), Err)
    }
}

fn unmute(uid: &str) -> Result<bool> {
    let Some(device) = Device::find(uid) else { return Ok(false) };
    levels::set_muted(&device, Direction::Input, false)?;
    Ok(true)
}

/// Unmutes devices that came back, and the one typing muted when it is no longer the input.
/// Does nothing without marked devices, and never blocks the caller.
pub fn unmute_left_behind() {
    if marks().read().is_empty() {
        return;
    }
    let started = std::thread::Builder::new().name("nitfix-mic".into()).spawn(|| {
        let mut shared = shared();
        let input = audio::default_device(Direction::Input).map(|device| device.uid);
        let done = if shared.typing == Typing::Muted && input.as_ref() == Some(&shared.device) {
            marks().unmute(input.as_deref(), unmute)
        } else if shared.typing == Typing::Muted {
            shared.apply(Event::Pause).map(drop)
        } else {
            marks().unmute(None, unmute)
        };
        if let Err(error) = done {
            log::error(format_args!("the microphone could not be unmuted: {error:#}"));
        }
    });
    if let Err(error) = started {
        log::error(format_args!("{error}"));
    }
}

impl Shared {
    fn apply(&mut self, event: Event) -> Result<Effect> {
        let (next, effect) = step(self.typing, event);
        match effect {
            Effect::Mute => {
                let device = audio::default_device(Direction::Input).context("There is no microphone")?;
                marks().add(&device.uid)?;
                if let Err(error) = levels::set_muted(&device, Direction::Input, true) {
                    marks().forget(&device.uid)?;
                    return Err(error);
                }
                self.device = device.uid;
            }
            Effect::Unmute => {
                self.typing = next;
                marks().unmute(None, unmute)?;
            }
            Effect::None if self.typing != next => marks().forget(&self.device)?,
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

#[derive(Default)]
pub struct MuteWhileTyping {
    watch: Option<audio::Watch>,
}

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
        self.watch = Some(audio::watch_default(Direction::Input, unmute_left_behind)?);
        unmute_left_behind();
        host.add_filter(
            self.id(),
            FilterSlot::Normal,
            Box::new(KeyFilter { post: host.poster(self.id()), last: None }),
        );
        Ok(())
    }

    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        let done = shared().apply(Event::Pause).map(drop);
        // A disconnected microphone is still muted and has to be noticed when it is back.
        if marks().read().is_empty() {
            self.watch = None;
        }
        done
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        let mut shared = shared();
        let event = match signal {
            Signal::Custom { name: TYPED, .. } if shared.typing == Typing::Muted => {
                Event::Key { in_use: true, muted: true }
            }
            Signal::Custom { name: TYPED, .. } => {
                if !audio::microphone_in_use() {
                    return Ok(());
                }
                // A device that is back but still muted would look like the user muted it.
                if let Err(error) = marks().unmute(None, unmute) {
                    log::error(format_args!("the microphone could not be unmuted: {error:#}"));
                }
                let Some(device) = audio::default_device(Direction::Input) else { return Ok(()) };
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
    {
        let mut shared = shared();
        // Only a mute of the same device replaces the one by typing.
        let claimed = target && shared.device == device.uid;
        if let Err(error) = shared.apply(if claimed { Event::Claimed } else { Event::Pause }) {
            log::error(format_args!("the microphone could not be unmuted: {error:#}"));
        }
        if target {
            marks().forget(&device.uid)?;
        }
    }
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
    fn a_microphone_unplugged_while_muted_is_unmuted_when_it_is_back() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("nitfix-mic-{}", std::process::id()));
        let marks = || Marks(StateFile::at(dir.join("marks.json")));
        marks().add("headset")?;
        marks().unmute(None, |_| Ok(false))?;
        // Typing goes on with another microphone, which must not replace the first.
        marks().add("built-in")?;
        marks().add("built-in")?;
        assert_eq!(marks().read(), ["headset", "built-in"]);
        let mut unmuted = Vec::new();
        marks().unmute(Some("built-in"), |uid| {
            unmuted.push(uid.to_owned());
            Ok(true)
        })?;
        assert_eq!((unmuted, marks().read()), (vec!["headset".to_owned()], vec!["built-in".to_owned()]));

        // One device that fails does not keep the others muted, and is tried again.
        marks().add("display")?;
        let failed = marks().unmute(None, |uid| if uid == "built-in" { anyhow::bail!("busy") } else { Ok(true) });
        assert!(failed.is_err());
        assert_eq!(marks().read(), ["built-in"]);
        marks().forget("built-in")?;
        marks().unmute(None, |_| anyhow::bail!("nothing is left"))?;
        std::fs::remove_dir_all(&dir)?;
        Ok(())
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
