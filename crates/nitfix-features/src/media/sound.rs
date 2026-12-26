//! Steps through the sound outputs.

use anyhow::{Context, Result};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output};
use nitfix_platform::{
    audio::{self, Direction},
    result_panel,
};

pub struct CycleOutput;

impl Feature for CycleOutput {
    fn id(&self) -> FeatureId {
        FeatureId::CycleAudioOutput
    }

    fn run(&mut self, _: &Invocation, _: &dyn Host) -> Result<Output> {
        let devices = audio::devices(Direction::Output);
        let ids: Vec<_> = devices.iter().map(|device| device.uid.as_str()).collect();
        let current = audio::default_device(Direction::Output);
        let at = next(&ids, current.as_ref().map(|device| device.uid.as_str())).context("There is no sound output")?;
        audio::set_default(Direction::Output, &devices[at])?;
        result_panel::show_message("speaker.wave.2.fill", &devices[at].name);
        Ok(Output { text: Some(devices[at].name.clone()), ..Output::default() })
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
    fn devices_wrap_around() {
        assert_eq!(next(&["a", "b", "c"], Some("a")), Some(1));
        assert_eq!(next(&["a", "b", "c"], Some("c")), Some(0));
        assert_eq!(next(&["a"], Some("a")), Some(0));
        assert_eq!(next(&["a", "b"], Some("unplugged")), Some(0));
        assert_eq!(next(&["a"], None), Some(0));
        assert_eq!(next(&[], None), None);
    }
}
