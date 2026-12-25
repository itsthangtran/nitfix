//! Display sleep and the screen saver.

use crate::{
    support::{background, failure},
    text_drag::BlockTextDrag,
};
use anyhow::Result;
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output, Signal};
use nitfix_platform::{apps, process};
use std::time::Duration;

/// Releasing the keys of a shortcut would wake the displays again.
const KEY_RELEASE: Duration = Duration::from_millis(800);

struct SleepDisplays;

impl Feature for SleepDisplays {
    fn id(&self) -> FeatureId {
        FeatureId::SleepDisplays
    }

    fn run(&mut self, _invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        host.wake_after(self.id(), KEY_RELEASE, 0);
        Ok(Output::default())
    }

    fn on_signal(&mut self, signal: &Signal, _host: &dyn Host) -> Result<()> {
        if matches!(signal, Signal::Timer { .. }) {
            process::run("/usr/bin/pmset", &["displaysleepnow"], Duration::from_secs(5))?;
        }
        Ok(())
    }
}

struct ScreenSaver;

impl Feature for ScreenSaver {
    fn id(&self) -> FeatureId {
        FeatureId::StartScreenSaver
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        if matches!(signal, Signal::Timer { .. }) {
            return background(host, self.id(), || apps::launch("com.apple.ScreenSaver.Engine", true));
        }
        failure(signal)
    }

    fn run(&mut self, _invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        host.wake_after(self.id(), KEY_RELEASE, 0);
        Ok(Output::default())
    }
}

pub fn features() -> Vec<Box<dyn Feature>> {
    vec![Box::new(SleepDisplays), Box::new(ScreenSaver), Box::new(BlockTextDrag)]
}
