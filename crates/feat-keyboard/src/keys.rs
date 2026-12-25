//! Small keyboard behaviors: shortcut sounds, no app switcher, no Caps Lock delay and the
//! keyboard backlight.

use crate::{combos, util};
use anyhow::Result;
use nitfix_core::{
    Feature, FeatureId, FilterSlot, Host, Input, InputFilter, Invocation, Key, KeyEvent, Output, Signal, Verdict,
    settings::{Control, Hotkey, OptionSpec},
};
use nitfix_platform::{hid, sounds, volume_step};
use serde_json::Value;
use std::time::Duration;

const TAB: Key = Key(48);
/// How many combinations Settings offers.
const SLOTS: usize = 8;

pub struct ShortcutSounds;

/// The sound of each filled slot.
fn rules(options: &Value) -> Vec<(Hotkey, String)> {
    (1..=SLOTS)
        .filter_map(|slot| {
            let hotkey = util::hotkey(options.get(format!("shortcut-{slot}"))?)?;
            Some((hotkey, util::text(options, &format!("sound-{slot}"), "Tink").to_owned()))
        })
        .collect()
}

fn sound_for<'a>(rules: &'a [(Hotkey, String)], event: &KeyEvent) -> Option<&'a str> {
    let pressed = Hotkey { key: event.key, mods: event.mods };
    rules.iter().find(|(hotkey, _)| !event.repeat && *hotkey == pressed).map(|(_, sound)| sound.as_str())
}

impl Feature for ShortcutSounds {
    fn id(&self) -> FeatureId {
        FeatureId::ShortcutSounds
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        let rules = rules(&host.options(self.id()));
        let post = host.poster(self.id());
        let filter = combos::listen(self.id(), move |event| {
            if let Some(sound) = sound_for(&rules, event) {
                post("play", sound.into());
            }
        });
        host.add_filter(self.id(), FilterSlot::Early, filter);
        Ok(())
    }

    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        combos::forget(self.id());
        sounds::stop();
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, _: &dyn Host) -> Result<()> {
        match signal {
            Signal::Custom { name: "play", data } => sounds::play(data.as_str().unwrap_or_default()),
            _ => Ok(()),
        }
    }

    /// `{"preview": "Ping"}` plays a sound and `{"stop": true}` ends it.
    fn run(&mut self, invocation: &Invocation, _: &dyn Host) -> Result<Output> {
        if let Some(sound) = invocation.args.get("preview").and_then(Value::as_str) {
            sounds::play(sound)?;
        } else {
            sounds::stop();
        }
        Ok(Output::default())
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        let choices: Vec<(String, String)> = sounds::all().into_keys().map(|name| (name.clone(), name)).collect();
        (1..=SLOTS)
            .flat_map(|slot| {
                let sound = Control::Choice { default: "Tink".into(), choices: choices.clone() };
                [
                    OptionSpec {
                        key: format!("shortcut-{slot}"),
                        label: format!("Shortcut {slot}"),
                        control: Control::Hotkey,
                    },
                    OptionSpec { key: format!("sound-{slot}"), label: format!("Sound {slot}"), control: sound },
                ]
            })
            .collect()
    }
}

#[derive(Default)]
struct NoSwitcher {
    swallowed: bool,
}

impl InputFilter for NoSwitcher {
    fn on_input(&mut self, input: &Input, _: Option<&str>) -> Verdict {
        match input {
            Input::KeyDown(KeyEvent { key: TAB, mods, .. }) if mods.command && !mods.control && !mods.option => {
                self.swallowed = true;
                Verdict::Consume
            }
            Input::KeyUp(KeyEvent { key: TAB, .. }) if std::mem::take(&mut self.swallowed) => Verdict::Consume,
            _ => Verdict::Pass,
        }
    }
}

pub struct DisableCommandTab;

impl Feature for DisableCommandTab {
    fn id(&self) -> FeatureId {
        FeatureId::DisableCommandTab
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        host.add_filter(self.id(), FilterSlot::Normal, Box::new(NoSwitcher::default()));
        Ok(())
    }
}

pub struct CapsLockDelay;

impl Feature for CapsLockDelay {
    fn id(&self) -> FeatureId {
        FeatureId::CapsLockDelay
    }

    fn enable(&mut self, _: &dyn Host) -> Result<()> {
        hid::remove_caps_lock_delay()
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        match signal {
            // Again once the keyboards have reconnected.
            Signal::DidWake => {
                host.wake_after(self.id(), Duration::from_secs(3), 1);
                hid::remove_caps_lock_delay()
            }
            Signal::Timer { .. } => hid::remove_caps_lock_delay(),
            _ => Ok(()),
        }
    }
}

pub struct Backlight {
    pub up: bool,
}

impl Feature for Backlight {
    fn id(&self) -> FeatureId {
        if self.up { FeatureId::KeyboardBrightnessUp } else { FeatureId::KeyboardBrightnessDown }
    }

    fn run(&mut self, _: &Invocation, host: &dyn Host) -> Result<Output> {
        if util::flag(&host.options(self.id()), "indicator", false) {
            volume_step::press(if self.up { volume_step::BACKLIGHT_UP } else { volume_step::BACKLIGHT_DOWN }, false);
        } else {
            hid::adjust_backlight(if self.up { 0.1 } else { -0.1 })?;
        }
        Ok(Output::default())
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![util::switch("indicator", "Show the on-screen indicator", false)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nitfix_core::Mods;
    use serde_json::json;

    #[test]
    fn only_the_exact_combination_plays_and_only_once_while_held() {
        let rules = rules(&json!({
            "shortcut-1": {"key": 1, "mods": {"command": true}}, "sound-1": "Ping",
            "shortcut-3": {"key": 2, "mods": {"command": true, "shift": true}},
            "sound-4": "Glass",
        }));
        assert_eq!(rules.len(), 2);
        let press = |key, shift, repeat| KeyEvent {
            key: Key(key),
            mods: Mods { command: true, shift, ..Mods::default() },
            repeat,
        };
        assert_eq!(sound_for(&rules, &press(1, false, false)), Some("Ping"));
        assert_eq!(sound_for(&rules, &press(1, false, true)), None);
        assert_eq!(sound_for(&rules, &press(1, true, false)), None);
        assert_eq!(sound_for(&rules, &press(2, true, false)), Some("Tink"));
    }

    #[test]
    fn only_the_app_switcher_is_swallowed() {
        let mut filter = NoSwitcher::default();
        let tab = |command, control, shift| KeyEvent {
            key: TAB,
            mods: Mods { command, control, shift, ..Mods::default() },
            repeat: false,
        };
        assert_eq!(filter.on_input(&Input::KeyDown(tab(false, false, false)), None), Verdict::Pass);
        assert_eq!(filter.on_input(&Input::KeyUp(tab(false, false, false)), None), Verdict::Pass);
        assert_eq!(filter.on_input(&Input::KeyDown(tab(false, true, false)), None), Verdict::Pass);
        for shift in [false, true] {
            assert_eq!(filter.on_input(&Input::KeyDown(tab(true, false, shift)), None), Verdict::Consume);
            // Command is often released first.
            assert_eq!(filter.on_input(&Input::KeyUp(tab(false, false, shift)), None), Verdict::Consume);
        }
        assert_eq!(filter.on_input(&Input::KeyUp(tab(false, false, false)), None), Verdict::Pass);
    }
}
