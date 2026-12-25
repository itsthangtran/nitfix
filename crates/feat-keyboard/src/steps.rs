//! Finer volume and brightness keys, and the fine steps that trackpad gestures use.

use crate::util;
use anyhow::Result;
use nitfix_core::{
    Feature, FeatureId, FilterSlot, Host, Input, InputFilter, Key, Mods, Signal, Verdict, settings::OptionSpec,
};
use nitfix_platform::{display, volume_step};
use serde_json::{Value, json};
use std::time::Duration;

/// A normal step is one sixteenth of the range, so a quarter step is this much.
const QUARTER: f32 = 1.0 / 64.0;
/// The brightness animation is well under way by then.
const CHECK_DELAY: Duration = Duration::from_millis(300);
pub const CHECK: u64 = 77;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Level {
    Volume,
    Brightness,
}

impl Level {
    /// The direction a media key or plain key code stands for.
    fn direction(self, input: &Input) -> Option<(u16, bool)> {
        let (code, up) = match (self, input) {
            (
                Self::Volume,
                Input::MediaKey { code: code @ (volume_step::VOLUME_UP | volume_step::VOLUME_DOWN), .. },
            ) => (u16::from(*code), *code == volume_step::VOLUME_UP),
            (
                Self::Brightness,
                Input::MediaKey { code: code @ (volume_step::BRIGHTNESS_UP | volume_step::BRIGHTNESS_DOWN), .. },
            ) => (u16::from(*code), *code == volume_step::BRIGHTNESS_UP),
            // Some keyboards send these as ordinary keys.
            (Self::Volume, Input::KeyDown(event) | Input::KeyUp(event)) if matches!(event.key, Key(72 | 73)) => {
                (event.key.0, event.key.0 == 72)
            }
            (Self::Brightness, Input::KeyDown(event) | Input::KeyUp(event)) if matches!(event.key, Key(144 | 145)) => {
                (event.key.0, event.key.0 == 144)
            }
            _ => return None,
        };
        Some((code, up))
    }
}

/// Presses the matching key in quarter steps. When macOS ignores that for the brightness, which
/// shows after a moment, sets the brightness itself from then on.
#[derive(Default)]
pub struct Stepper {
    direct: bool,
    /// Brightness before the first unchecked press, and the change since.
    unchecked: Option<(f32, f32)>,
}

/// True when the brightness stayed the same although there was room to change it.
fn was_ignored(before: f32, change: f32, now: f32) -> bool {
    let expected = (before + change).clamp(0.0, 1.0);
    (expected - before).abs() > QUARTER / 2.0 && (now - before).abs() < QUARTER / 8.0
}

impl Stepper {
    /// Moves by quarter steps, up when positive. The feature must pass [`CHECK`] timers on.
    pub fn move_by(&mut self, level: Level, quarters: i32, id: FeatureId, host: &dyn Host) -> Result<()> {
        let change = quarters as f32 * QUARTER;
        if level == Level::Brightness {
            if self.direct {
                return display::set_brightness(display::brightness()? + change);
            }
            match &mut self.unchecked {
                Some((_, total)) => *total += change,
                None => {
                    if let Ok(before) = display::brightness() {
                        self.unchecked = Some((before, change));
                        host.wake_after(id, CHECK_DELAY, CHECK);
                    }
                }
            }
        }
        let code = match (level, quarters > 0) {
            (Level::Volume, true) => volume_step::VOLUME_UP,
            (Level::Volume, false) => volume_step::VOLUME_DOWN,
            (Level::Brightness, true) => volume_step::BRIGHTNESS_UP,
            (Level::Brightness, false) => volume_step::BRIGHTNESS_DOWN,
        };
        (0..quarters.unsigned_abs().min(16)).for_each(|_| volume_step::press(code, true));
        Ok(())
    }

    pub fn check(&mut self) -> Result<()> {
        let Some((before, change)) = self.unchecked.take() else { return Ok(()) };
        if was_ignored(before, change, display::brightness()?) {
            self.direct = true;
            display::set_brightness(before + change)?;
        }
        Ok(())
    }
}

#[derive(Debug, PartialEq)]
enum Step {
    Pass,
    Swallow,
    Fine { up: bool },
    Full { up: bool },
}

struct Keys {
    level: Level,
    held: Vec<u16>,
}

impl Keys {
    fn step(&mut self, input: &Input) -> Step {
        let Some((code, up)) = self.level.direction(input) else { return Step::Pass };
        let (down, mods) = match input {
            Input::MediaKey { down, mods, .. } => (*down, *mods),
            Input::KeyDown(event) => (true, event.mods),
            Input::KeyUp(event) => (false, event.mods),
            _ => return Step::Pass,
        };
        if !down {
            let ours = self.held.contains(&code);
            self.held.retain(|other| *other != code);
            return if ours { Step::Swallow } else { Step::Pass };
        }
        let Mods { command, control, option, shift, .. } = mods;
        // Option+Shift is already the smallest step of macOS.
        if command || control || (option && shift) {
            return Step::Pass;
        }
        if !self.held.contains(&code) {
            self.held.push(code);
        }
        if option { Step::Full { up } } else { Step::Fine { up } }
    }
}

struct Filter {
    keys: Keys,
    quarters: i32,
    post: Box<dyn Fn(&'static str, Value) + Send + Sync>,
}

impl InputFilter for Filter {
    fn on_input(&mut self, input: &Input, _: Option<&str>) -> Verdict {
        let (quarters, up) = match self.keys.step(input) {
            Step::Pass => return Verdict::Pass,
            Step::Swallow => return Verdict::Consume,
            Step::Fine { up } => (self.quarters, up),
            Step::Full { up } => (4, up),
        };
        (self.post)("step", json!(if up { quarters } else { -quarters }));
        Verdict::Consume
    }
}

pub struct KeySteps {
    level: Level,
    stepper: Stepper,
}

impl KeySteps {
    pub fn new(level: Level) -> Self {
        Self { level, stepper: Stepper::default() }
    }
}

impl Feature for KeySteps {
    fn id(&self) -> FeatureId {
        match self.level {
            Level::Volume => FeatureId::VolumeKeySteps,
            Level::Brightness => FeatureId::BrightnessKeySteps,
        }
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        self.stepper = Stepper::default();
        let quarters = if util::text(&host.options(self.id()), "step", "half") == "quarter" { 1 } else { 2 };
        let filter =
            Filter { keys: Keys { level: self.level, held: Vec::new() }, quarters, post: host.poster(self.id()) };
        host.add_filter(self.id(), FilterSlot::Normal, Box::new(filter));
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        match signal {
            Signal::Custom { name: "step", data } => {
                let quarters = data.as_i64().and_then(|quarters| i32::try_from(quarters).ok()).unwrap_or(0);
                self.stepper.move_by(self.level, quarters, self.id(), host)
            }
            Signal::Timer { token: CHECK } => self.stepper.check(),
            _ => Ok(()),
        }
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![util::choice("step", "Step size", "half", &[("half", "Half"), ("quarter", "Quarter")])]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nitfix_core::KeyEvent;

    fn media(code: u8, down: bool, mods: Mods) -> Input {
        Input::MediaKey { code, down, repeat: false, mods }
    }

    #[test]
    fn plain_keys_are_finer_and_option_gives_a_full_step() {
        let mut keys = Keys { level: Level::Volume, held: Vec::new() };
        let option = Mods { option: true, ..Mods::default() };
        assert_eq!(keys.step(&media(0, true, Mods::default())), Step::Fine { up: true });
        assert_eq!(keys.step(&media(0, true, Mods::default())), Step::Fine { up: true });
        assert_eq!(keys.step(&media(0, false, Mods::default())), Step::Swallow);
        assert_eq!(keys.step(&media(1, true, option)), Step::Full { up: false });
        assert_eq!(keys.step(&media(1, false, Mods::default())), Step::Swallow);
    }

    #[test]
    fn native_fine_steps_and_other_keys_are_left_alone() {
        let mut keys = Keys { level: Level::Brightness, held: Vec::new() };
        let both = Mods { option: true, shift: true, ..Mods::default() };
        assert_eq!(keys.step(&media(2, true, both)), Step::Pass);
        assert_eq!(keys.step(&media(2, false, both)), Step::Pass);
        assert_eq!(keys.step(&media(0, true, Mods::default())), Step::Pass);
        let event = KeyEvent { key: Key(145), mods: Mods::default(), repeat: false };
        assert_eq!(keys.step(&Input::KeyDown(event)), Step::Fine { up: false });
        assert_eq!(keys.step(&Input::KeyUp(event)), Step::Swallow);
        assert_eq!(keys.step(&Input::KeyDown(KeyEvent { key: Key(0), ..event })), Step::Pass);
    }

    #[test]
    fn a_press_without_room_does_not_count_as_ignored() {
        assert!(was_ignored(0.5, QUARTER, 0.5));
        assert!(!was_ignored(0.5, QUARTER, 0.5 + QUARTER));
        assert!(!was_ignored(1.0, QUARTER, 1.0));
        assert!(!was_ignored(0.0, -QUARTER, 0.0));
    }
}
