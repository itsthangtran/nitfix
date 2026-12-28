//! Mutes the microphone and turns it on again.

use crate::media::state::StateFile;
use anyhow::{Context, Result};
use nitfix_core::{Feature, FeatureId, Host, Output};
use nitfix_platform::{
    audio::{self, Device, Direction},
    log, result_panel,
};
use serde_json::{Value, json};
use std::sync::{Mutex, MutexGuard, PoisonError};

const INPUT: Direction = Direction::Input;
/// Used when a silent microphone never had its volume saved.
const HALF: f32 = 0.5;

fn is_muted(device: &Device) -> bool {
    device.muted(INPUT).unwrap_or_else(|| device.volume(INPUT).is_some_and(|volume| volume <= 0.0))
}

/// A microphone without a mute switch gets volume zero, and its old volume when it is unmuted.
fn set_muted(device: &Device, muted: bool) -> Result<()> {
    if is_muted(device) == muted {
        return Ok(());
    }
    if device.muted(INPUT).is_some() {
        return device.set_muted(INPUT, muted);
    }
    let file = StateFile::new("silenced-inputs");
    let mut saved = file.read().filter(Value::is_object).unwrap_or_else(|| json!({}));
    if muted {
        saved[&device.uid] = json!(device.volume(INPUT));
        file.write(&saved)?;
        return device.set_volume(INPUT, 0.0);
    }
    let volume = saved.get(&device.uid).and_then(Value::as_f64).map_or(HALF, |volume| volume as f32);
    device.set_volume(INPUT, volume)
}

struct Work {
    /// The latest state the user asked for that is not done yet.
    wanted: Option<bool>,
    running: bool,
}

static WORK: Mutex<Work> = Mutex::new(Work { wanted: None, running: false });

fn lock() -> MutexGuard<'static, Work> {
    WORK.lock().unwrap_or_else(PoisonError::into_inner)
}

fn microphone() -> Result<Device> {
    audio::default_device(INPUT).context("There is no microphone")
}

/// A change that is still in progress counts as done.
fn muted(work: &Work) -> Result<bool> {
    let device = microphone()?;
    Ok(work.wanted.unwrap_or_else(|| is_muted(&device)))
}

pub struct ToggleMic;

impl Feature for ToggleMic {
    fn id(&self) -> FeatureId {
        FeatureId::ToggleMicMute
    }

    /// "on" means the microphone is muted. The change happens on a worker thread, because a
    /// wireless device can take a while. A newer request replaces one that has not begun.
    fn run(&mut self, _: &dyn Host) -> Result<Output> {
        let mut work = lock();
        let muted = !muted(&work)?;
        work.wanted = Some(muted);
        if !work.running {
            std::thread::Builder::new().name("nitfix-mic".into()).spawn(change)?;
            work.running = true;
        }
        Ok(Output { text: Some(if muted { "on" } else { "off" }.into()) })
    }

    fn state(&self) -> Result<Option<bool>> {
        muted(&lock()).map(Some)
    }
}

fn change() {
    loop {
        let muted = {
            let mut work = lock();
            work.running = work.wanted.is_some();
            let Some(muted) = work.wanted else { return };
            muted
        };
        let done = microphone().and_then(|device| set_muted(&device, muted));
        {
            let mut work = lock();
            // A request that came meanwhile stays and is done next.
            if work.wanted == Some(muted) {
                work.wanted = None;
            }
        }
        match done {
            Ok(()) if muted => result_panel::show_message("mic.slash.fill", "Microphone muted"),
            Ok(()) => result_panel::show_message("mic.fill", "Microphone on"),
            Err(error) => {
                log::error(format_args!("microphone: {error:#}"));
                result_panel::show_message("exclamationmark.triangle", &format!("{error:#}"));
            }
        }
    }
}
