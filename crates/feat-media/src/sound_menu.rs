//! The Sound item in the menu bar: inputs in its menu, and when it shows.

use crate::{
    levels, options,
    state::{Setting, StateFile},
};
use anyhow::Result;
use nitfix_core::{
    Feature, FeatureId, FilterSlot, Host, Input, InputFilter, Key, Mods, MouseButton, Signal, Synth, Verdict,
    settings::OptionSpec,
};
use nitfix_platform::{
    Rect, apps,
    audio::{self, Direction},
    ax::Element,
    defaults::Domain,
    log, synth,
};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError, Sender},
    },
    time::Duration,
};

/// Processes that have owned the Sound item.
const OWNERS: [&str; 3] = ["com.apple.controlcenter", "com.apple.MenuBarAgent", "com.apple.systemuiserver"];
const ITEM: &str = "com.apple.menuextra.sound";
const OPTION: Key = Key(58);
const HELD: Mods = Mods { command: false, shift: false, option: true, control: false, function: false };
const CLICKED: &str = "clicked";
const TIMER: u64 = 1;
/// The menu reads the Option key once, while it opens.
const HOLD: Duration = Duration::from_millis(350);
const REFRESH: Duration = Duration::from_secs(2);

enum News {
    MenuBarMoved,
    Stop,
}

/// Opens the Sound menu as an Option-click does, which is when it lists the inputs.
#[derive(Default)]
pub struct Inputs {
    finder: Option<Sender<News>>,
    held: Arc<AtomicBool>,
}

struct Click {
    items: Arc<Mutex<Vec<Rect>>>,
    held: Arc<AtomicBool>,
    post: Box<dyn Fn(&'static str, Value) + Send + Sync>,
    swallow_up: bool,
}

impl InputFilter for Click {
    fn on_input(&mut self, input: &Input, _: Option<&str>) -> Verdict {
        match input {
            Input::MouseDown { button: MouseButton::Left, at, mods, .. } => {
                self.swallow_up = false;
                let bare = Mods { function: mods.function, ..Mods::default() } == *mods;
                // A list that is being renewed only costs one plain click.
                let inside = self.items.try_lock().is_ok_and(|items| items.iter().any(|item| item.contains(*at)));
                if !bare || !inside {
                    return Verdict::Pass;
                }
                self.swallow_up = true;
                self.held.store(true, Ordering::Release);
                (self.post)(CLICKED, Value::Null);
                Verdict::Replace(vec![
                    Synth::KeyDown { key: OPTION, mods: HELD },
                    Synth::Click { button: MouseButton::Left, at: *at, mods: HELD },
                ])
            }
            Input::MouseUp { button: MouseButton::Left, .. } if std::mem::take(&mut self.swallow_up) => {
                Verdict::Consume
            }
            _ => Verdict::Pass,
        }
    }
}

impl Inputs {
    fn release(&self) {
        if self.held.swap(false, Ordering::AcqRel) {
            synth::post(&[Synth::KeyUp { key: OPTION, mods: Mods::default() }]);
        }
    }

    fn stop(&mut self) {
        if let Some(finder) = self.finder.take() {
            let _ = finder.send(News::Stop);
        }
    }
}

impl Feature for Inputs {
    fn id(&self) -> FeatureId {
        FeatureId::SoundMenuInputs
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        self.stop();
        self.release();
        let items = Arc::new(Mutex::new(Vec::new()));
        let (tx, rx) = mpsc::channel();
        let found = items.clone();
        std::thread::Builder::new().name("nitfix-sound-menu".into()).spawn(move || {
            loop {
                let frames = item_frames();
                *found.lock().unwrap_or_else(PoisonError::into_inner) = frames;
                match rx.recv_timeout(REFRESH) {
                    // The bar settles a moment after another app comes forward.
                    Ok(News::MenuBarMoved) => std::thread::sleep(Duration::from_millis(150)),
                    Err(RecvTimeoutError::Timeout) => {}
                    Ok(News::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        })?;
        self.finder = Some(tx);
        let click = Click { items, held: self.held.clone(), post: host.poster(self.id()), swallow_up: false };
        host.add_filter(self.id(), FilterSlot::Normal, Box::new(click));
        Ok(())
    }

    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        self.stop();
        self.release();
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        match signal {
            Signal::Custom { name: CLICKED, .. } => host.wake_after(self.id(), HOLD, TIMER),
            Signal::Timer { token: TIMER } => self.release(),
            Signal::AppActivated { .. } => {
                if let Some(finder) = &self.finder {
                    let _ = finder.send(News::MenuBarMoved);
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// Every place of the Sound item. Each display has its own menu bar.
fn item_frames() -> Vec<Rect> {
    let children = |element: &Element| element.elements("AXChildren").unwrap_or_default();
    OWNERS
        .iter()
        .flat_map(|owner| apps::find(owner))
        .filter_map(|app| Element::app(app.pid).element("AXExtrasMenuBar").ok())
        // Items sit in the bar itself or in a group of their own.
        .flat_map(|bar| children(&bar).into_iter().flat_map(|item| [vec![item.clone()], children(&item)].concat()))
        .filter(|item| item.string("AXIdentifier").is_ok_and(|id| id == ITEM))
        .filter_map(|item| item.frame().ok())
        .filter(|frame| frame.width > 0.0 && frame.height > 0.0)
        .collect()
}

const CHANGED: &str = "changed";
/// Control Center stores "show in the menu bar" and "always" as flags, and hiding as another.
const SHOWN: u32 = 18;
const HIDDEN: u32 = 8;

fn icon() -> Setting {
    let domain = Domain::app("com.apple.controlcenter").by_host();
    Setting { domain, key: "Sound", saved: StateFile::new("sound-icon-by-mute") }
}

#[derive(Default)]
pub struct IconByMute {
    watch: Option<audio::Watch>,
}

impl IconByMute {
    fn apply(&self, host: &dyn Host) -> Result<()> {
        let when = host.options(self.id());
        let muted =
            audio::default_device(Direction::Output).is_some_and(|device| levels::is_muted(&device, Direction::Output));
        let value = icon_value(options::text(&when, "show-when", "muted"), muted);
        if icon().domain.read("Sound")? != Some(json!(value)) || icon().saved.read().is_none() {
            icon().change(&json!(value))?;
            log::info(format_args!("Sound icon {}", if value == SHOWN { "shown" } else { "hidden" }));
        }
        Ok(())
    }
}

fn icon_value(when: &str, muted: bool) -> u32 {
    if (when == "unmuted") != muted { SHOWN } else { HIDDEN }
}

impl Feature for IconByMute {
    fn id(&self) -> FeatureId {
        FeatureId::SoundIconByMute
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        let post = host.poster(self.id());
        self.watch = Some(audio::watch_default(Direction::Output, move || post(CHANGED, Value::Null))?);
        self.apply(host)
    }

    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        self.watch = None;
        icon().restore().map(drop)
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        match signal {
            Signal::Custom { name: CHANGED, .. } if self.watch.is_some() => self.apply(host),
            _ => Ok(()),
        }
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![options::choice(
            "show-when",
            "Show the icon",
            "muted",
            &[("muted", "While muted"), ("unmuted", "While not muted")],
        )]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_shows_in_the_chosen_state_only() {
        assert_eq!([icon_value("muted", true), icon_value("muted", false)], [SHOWN, HIDDEN]);
        assert_eq!([icon_value("unmuted", true), icon_value("unmuted", false)], [HIDDEN, SHOWN]);
    }

    #[test]
    fn only_a_plain_click_on_the_item_is_changed() {
        let held = Arc::new(AtomicBool::new(false));
        let items = Arc::new(Mutex::new(vec![Rect { x: 100.0, y: 0.0, width: 30.0, height: 24.0 }]));
        let mut click = Click { items, held: held.clone(), post: Box::new(|_, _| {}), swallow_up: false };
        let down = |at, mods| Input::MouseDown { button: MouseButton::Left, at, mods, clicks: 1 };
        let up = Input::MouseUp { button: MouseButton::Left, at: (110.0, 10.0), mods: Mods::default() };
        assert_eq!(click.on_input(&down((10.0, 10.0), Mods::default()), None), Verdict::Pass);
        assert_eq!(click.on_input(&up, None), Verdict::Pass);
        // Command-drag moves the item, and Option already shows the inputs.
        for mods in [HELD, Mods { command: true, ..Mods::default() }] {
            assert_eq!(click.on_input(&down((110.0, 10.0), mods), None), Verdict::Pass);
        }
        assert!(!held.load(Ordering::Relaxed));
        assert!(
            matches!(click.on_input(&down((110.0, 10.0), Mods::default()), None), Verdict::Replace(events) if events.len() == 2)
        );
        assert!(held.load(Ordering::Relaxed));
        assert_eq!(click.on_input(&up, None), Verdict::Consume);
        assert_eq!(click.on_input(&up, None), Verdict::Pass);
    }
}
