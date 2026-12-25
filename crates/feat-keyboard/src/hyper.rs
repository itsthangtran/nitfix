//! Caps Lock as Control, Option, Shift and Command together. The key is remapped to F18, which
//! no Apple keyboard has, and the filter adds the modifiers to whatever is pressed meanwhile.

use crate::{combos, lock};
use anyhow::{Context, Result};
use nitfix_core::{
    Feature, FeatureId, FilterSlot, Host, Input, InputFilter, Key, KeyEvent, Mods, MouseButton, Signal, Synth, Verdict,
};
use nitfix_platform::{
    hid::{self, CAPS_LOCK, F18, Mapping},
    log, paths,
};
use serde_json::{Value, json};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    time::Duration,
};

const HYPER_KEY: Key = Key(79);
const CAPS_KEY: Key = Key(57);
const SETTLED: u64 = 1;

/// Decides what happens to each event while the remap is active.
#[derive(Default)]
struct Hyper {
    held: bool,
    keys: Vec<Key>,
    buttons: Vec<MouseButton>,
}

fn all(function: bool) -> Mods {
    Mods { command: true, shift: true, option: true, control: true, function }
}

impl Hyper {
    fn step(&mut self, input: &Input) -> Verdict {
        match input {
            Input::KeyDown(event) if event.key == HYPER_KEY => {
                self.held = true;
                Verdict::Consume
            }
            Input::KeyUp(event) if event.key == HYPER_KEY => {
                self.held = false;
                Verdict::Consume
            }
            // A key keeps its modifiers until it is released, so no app sees half a combination.
            Input::KeyDown(event) if self.held || self.keys.contains(&event.key) => {
                let mods = all(event.mods.function);
                if !self.keys.contains(&event.key) {
                    self.keys.push(event.key);
                }
                combos::report(&KeyEvent { mods, ..*event });
                Verdict::Replace(vec![Synth::KeyDown { key: event.key, mods }])
            }
            Input::KeyUp(event) if self.keys.contains(&event.key) => {
                self.keys.retain(|key| *key != event.key);
                Verdict::Replace(vec![Synth::KeyUp { key: event.key, mods: all(event.mods.function) }])
            }
            Input::MouseDown { button, at, .. } if self.held => {
                self.buttons.push(*button);
                Verdict::Replace(vec![Synth::Click { button: *button, at: *at, mods: all(false) }])
            }
            Input::MouseUp { button, .. } if self.buttons.contains(button) => {
                self.buttons.retain(|other| other != button);
                Verdict::Consume
            }
            Input::MouseDragged { button, .. } if self.buttons.contains(button) => Verdict::Consume,
            _ => Verdict::Pass,
        }
    }
}

struct Filter {
    hyper: Hyper,
    post: Box<dyn Fn(&'static str, Value) + Send + Sync>,
}

impl InputFilter for Filter {
    fn on_input(&mut self, input: &Input, _: Option<&str>) -> Verdict {
        if lock::is_active() {
            self.hyper = Hyper::default();
            return Verdict::Pass;
        }
        // A real Caps Lock event means that a keyboard is not remapped.
        if matches!(input, Input::ModsChanged { key: CAPS_KEY, .. }) {
            (self.post)("remap", Value::Null);
        }
        self.hyper.step(input)
    }
}

fn with_hyper(current: &[Mapping]) -> Vec<Mapping> {
    let others = current.iter().copied().filter(|map| map.from != CAPS_LOCK);
    others.chain([Mapping { from: CAPS_LOCK, to: F18 }]).collect()
}

/// Puts back what Caps Lock did before, unless something else remapped it since.
fn without_hyper(current: &[Mapping], original: Option<u64>) -> Vec<Mapping> {
    let ours = Mapping { from: CAPS_LOCK, to: F18 };
    if !current.contains(&ours) {
        return current.to_vec();
    }
    let others = current.iter().copied().filter(|map| *map != ours);
    others.chain(original.map(|to| Mapping { from: CAPS_LOCK, to })).collect()
}

/// Exists exactly while Caps Lock may be remapped, so that a crash is noticed at the next launch.
struct Record(PathBuf);

impl Record {
    /// The outer `None` means there is no record.
    fn read(&self) -> Result<Option<Option<u64>>> {
        match fs::read(&self.0) {
            // A damaged record still proves that the remap is ours.
            Ok(bytes) => {
                Ok(Some(serde_json::from_slice::<Value>(&bytes).ok().and_then(|value| value.get("original")?.as_u64())))
            }
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).with_context(|| format!("{} is not readable", self.0.display())),
        }
    }

    /// Keeps an existing record: it is from before a crash, when the original was still visible.
    fn begin(&self, current: &[Mapping]) -> Result<()> {
        if self.read()?.is_some() {
            return Ok(());
        }
        let original = current.iter().find(|map| map.from == CAPS_LOCK).map(|map| map.to);
        fs::create_dir_all(self.0.parent().unwrap_or(Path::new("/")))?;
        fs::write(&self.0, json!({ "original": original }).to_string())
            .with_context(|| format!("{} could not be written", self.0.display()))
    }

    fn end(&self) -> Result<()> {
        match fs::remove_file(&self.0) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }
}

pub struct HyperKey {
    record: Record,
}

/// Undoes a remap that a crash left behind, whether or not the feature is still on.
pub fn recover() {
    if let Err(error) = HyperKey::new().restore() {
        log::error(format_args!("hyper-key: {error:#}"));
    }
}

impl HyperKey {
    pub fn new() -> Self {
        Self { record: Record(paths::support_dir().join("hyper-key.json")) }
    }

    fn restore(&self) -> Result<()> {
        if let Some(original) = self.record.read()? {
            hid::set_mappings(&without_hyper(&hid::mappings()?, original))?;
            self.record.end()?;
        }
        Ok(())
    }

    fn remap(&self) -> Result<()> {
        let current = hid::mappings()?;
        self.record.begin(&current)?;
        hid::set_mappings(&with_hyper(&current))?;
        hid::release_caps_lock()
    }
}

impl Feature for HyperKey {
    fn id(&self) -> FeatureId {
        FeatureId::HyperKey
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        self.remap()?;
        host.add_filter(
            self.id(),
            FilterSlot::Early,
            Box::new(Filter { hyper: Hyper::default(), post: host.poster(self.id()) }),
        );
        Ok(())
    }

    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        self.restore()
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        match signal {
            // Keyboards come back a moment after wake.
            Signal::DidWake | Signal::ScreenUnlocked => {
                host.wake_after(self.id(), Duration::from_secs(2), SETTLED);
                Ok(())
            }
            Signal::Timer { .. } | Signal::Custom { .. } => self.remap(),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: u16) -> KeyEvent {
        KeyEvent { key: Key(code), mods: Mods::default(), repeat: false }
    }

    const T: Key = Key(17);

    #[test]
    fn a_tap_does_nothing_and_other_keys_stay_plain() {
        let mut hyper = Hyper::default();
        assert_eq!(hyper.step(&Input::KeyDown(key(79))), Verdict::Consume);
        assert_eq!(hyper.step(&Input::KeyUp(key(79))), Verdict::Consume);
        assert_eq!(hyper.step(&Input::KeyDown(key(17))), Verdict::Pass);
        assert_eq!(hyper.step(&Input::KeyUp(key(17))), Verdict::Pass);
    }

    #[test]
    fn a_key_released_after_caps_lock_still_ends_its_combination() {
        let mut hyper = Hyper::default();
        hyper.step(&Input::KeyDown(key(79)));
        assert_eq!(
            hyper.step(&Input::KeyDown(key(17))),
            Verdict::Replace(vec![Synth::KeyDown { key: T, mods: all(false) }])
        );
        hyper.step(&Input::KeyUp(key(79)));
        assert_eq!(
            hyper.step(&Input::KeyUp(key(17))),
            Verdict::Replace(vec![Synth::KeyUp { key: T, mods: all(false) }])
        );
        assert_eq!(hyper.step(&Input::KeyDown(key(17))), Verdict::Pass);
    }

    #[test]
    fn a_key_pressed_before_caps_lock_is_released_plain() {
        let mut hyper = Hyper::default();
        hyper.step(&Input::KeyDown(key(17)));
        hyper.step(&Input::KeyDown(key(79)));
        assert_eq!(hyper.step(&Input::KeyUp(key(17))), Verdict::Pass);
    }

    #[test]
    fn a_click_gets_the_modifiers_once() {
        let mut hyper = Hyper::default();
        hyper.step(&Input::KeyDown(key(79)));
        let (button, at, mods) = (MouseButton::Left, (1.0, 2.0), Mods::default());
        assert_eq!(
            hyper.step(&Input::MouseDown { button, at, mods, clicks: 1 }),
            Verdict::Replace(vec![Synth::Click { button, at, mods: all(false) }])
        );
        hyper.step(&Input::KeyUp(key(79)));
        assert_eq!(hyper.step(&Input::MouseUp { button, at, mods }), Verdict::Consume);
        assert_eq!(hyper.step(&Input::MouseUp { button, at, mods }), Verdict::Pass);
    }

    #[test]
    fn other_remaps_survive_and_the_original_returns() {
        let other = Mapping { from: 1, to: 2 };
        let escape = Mapping { from: CAPS_LOCK, to: 0x7_0000_0029 };
        let active = with_hyper(&[escape, other]);
        assert_eq!(active, [other, Mapping { from: CAPS_LOCK, to: F18 }]);
        assert_eq!(with_hyper(&active), active);
        assert_eq!(without_hyper(&active, Some(escape.to)), [other, escape]);
        assert_eq!(without_hyper(&active, None), [other]);
        assert_eq!(without_hyper(&[escape], Some(9)), [escape]);
    }

    #[test]
    fn the_record_keeps_the_state_from_before_a_crash() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("nitfix-hyper-{}", std::process::id()));
        let record = Record(dir.join("state/hyper-key.json"));
        assert_eq!(record.read()?, None);
        record.begin(&[Mapping { from: CAPS_LOCK, to: 41 }])?;
        record.begin(&with_hyper(&[]))?;
        assert_eq!(record.read()?, Some(Some(41)));
        record.end()?;
        record.end()?;
        assert_eq!(record.read()?, None);
        record.begin(&[])?;
        assert_eq!(record.read()?, Some(None));
        fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
