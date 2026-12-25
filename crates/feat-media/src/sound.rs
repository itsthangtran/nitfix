//! Output mute, the volume limit after wake, and stepping through sound devices.

use crate::{
    levels,
    options::{self, Request, on_off},
};
use anyhow::{Context, Result};
use nitfix_core::{
    Feature, FeatureId, Host, Invocation, Output, Signal,
    settings::{Control, OptionSpec},
};
use nitfix_platform::{
    audio::{self, Direction},
    result_panel,
};
use std::time::Duration;

const TIMER: u64 = 1;
/// Bluetooth and display speakers come back a moment after the Mac wakes.
const SECOND_LOOK: Duration = Duration::from_secs(2);

pub struct ToggleMute;

impl Feature for ToggleMute {
    fn id(&self) -> FeatureId {
        FeatureId::ToggleSoundMute
    }

    fn run(&mut self, invocation: &Invocation, _: &dyn Host) -> Result<Output> {
        let request = Request::read(&invocation.args)?;
        let device = audio::default_device(Direction::Output).context("There is no sound output")?;
        let now = levels::is_muted(&device, Direction::Output);
        let Some(target) = request.target(now) else { return Ok(on_off(now)) };
        levels::set_muted(&device, Direction::Output, target)?;
        let (icon, text) =
            if target { ("speaker.slash.fill", "Sound muted") } else { ("speaker.wave.2.fill", "Sound on") };
        result_panel::show_message(icon, text);
        Ok(on_off(target))
    }
}

pub struct VolumeLimit;

impl Feature for VolumeLimit {
    fn id(&self) -> FeatureId {
        FeatureId::VolumeLimitWake
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        match signal {
            Signal::DidWake | Signal::ScreenUnlocked => host.wake_after(self.id(), SECOND_LOOK, TIMER),
            Signal::Timer { token: TIMER } => {}
            _ => return Ok(()),
        }
        let limit = options::number(&host.options(self.id()), "max-volume", 50.0);
        let Some(device) = audio::default_device(Direction::Output) else { return Ok(()) };
        match device.volume(Direction::Output).and_then(|volume| lowered(volume, limit)) {
            Some(volume) => device.set_volume(Direction::Output, volume),
            None => Ok(()),
        }
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        let control = Control::Number { default: 50.0, min: 0.0, max: 100.0, step: 5.0, unit: "%".into() };
        vec![options::spec("max-volume", "Maximum volume", control)]
    }
}

/// The volume to set, or `None` when the current one is not above the limit.
fn lowered(volume: f32, percent: f64) -> Option<f32> {
    let limit = (percent.clamp(0.0, 100.0) / 100.0) as f32;
    // Devices round to their own steps, so a hair above the limit is the limit.
    (volume > limit + 0.005).then_some(limit)
}

pub struct Cycle(pub Direction);

impl Feature for Cycle {
    fn id(&self) -> FeatureId {
        match self.0 {
            Direction::Output => FeatureId::CycleAudioOutput,
            Direction::Input => FeatureId::CycleAudioInput,
        }
    }

    fn run(&mut self, _: &Invocation, _: &dyn Host) -> Result<Output> {
        let devices = audio::devices(self.0);
        let ids: Vec<_> = devices.iter().map(|device| device.uid.as_str()).collect();
        let current = audio::default_device(self.0);
        let (none, icon) = match self.0 {
            Direction::Output => ("There is no sound output", "speaker.wave.2.fill"),
            Direction::Input => ("There is no microphone", "mic.fill"),
        };
        let next = &devices[next(&ids, current.as_ref().map(|device| device.uid.as_str())).context(none)?];
        audio::set_default(self.0, next)?;
        result_panel::show_message(icon, &next.name);
        Ok(Output { text: Some(next.name.clone()), ..Output::default() })
    }
}

fn next(devices: &[&str], current: Option<&str>) -> Option<usize> {
    let after = devices.iter().position(|device| Some(*device) == current).map_or(0, |at| at + 1);
    (!devices.is_empty()).then(|| after % devices.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limit_only_lowers() {
        assert_eq!(lowered(0.8, 50.0), Some(0.5));
        assert_eq!(lowered(0.3, 50.0), None);
        assert_eq!(lowered(0.5, 50.0), None);
        assert_eq!(lowered(0.503, 50.0), None);
        assert_eq!(lowered(1.0, 400.0), None);
        assert_eq!(lowered(0.1, 0.0), Some(0.0));
    }

    #[test]
    fn devices_wrap_around() {
        assert_eq!(next(&["a", "b", "c"], Some("a")), Some(1));
        assert_eq!(next(&["a", "b", "c"], Some("c")), Some(0));
        assert_eq!(next(&["a"], Some("a")), Some(0));
        assert_eq!(next(&["a", "b"], Some("unplugged")), Some(0));
        assert_eq!(next(&["a"], None), Some(0));
        assert_eq!(next(&[], None), None);
    }
}
