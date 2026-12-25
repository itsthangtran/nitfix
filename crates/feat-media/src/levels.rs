//! Mute that also works for devices without a mute switch.

use crate::state::StateFile;
use anyhow::Result;
use nitfix_platform::audio::{Device, Direction};
use serde_json::{Value, json};

/// Used when a silent device never had its volume saved.
const HALF: f32 = 0.5;

fn volumes(direction: Direction) -> StateFile {
    StateFile::new(match direction {
        Direction::Input => "silenced-inputs",
        Direction::Output => "silenced-outputs",
    })
}

pub fn is_muted(device: &Device, direction: Direction) -> bool {
    device.muted(direction).unwrap_or_else(|| device.volume(direction).is_some_and(|volume| volume <= 0.0))
}

/// A device without a mute switch gets volume zero, and its old volume when it is unmuted.
pub fn set_muted(device: &Device, direction: Direction, muted: bool) -> Result<()> {
    if is_muted(device, direction) == muted {
        return Ok(());
    }
    if device.muted(direction).is_some() {
        return device.set_muted(direction, muted);
    }
    let file = volumes(direction);
    let mut saved = file.read().filter(Value::is_object).unwrap_or_else(|| json!({}));
    if muted {
        saved[&device.uid] = json!(device.volume(direction));
        file.write(&saved)?;
        return device.set_volume(direction, 0.0);
    }
    let volume = saved.get(&device.uid).and_then(Value::as_f64).map_or(HALF, |volume| volume as f32);
    device.set_volume(direction, volume)
}
