//! Display sleep, the screen saver, and text dragging.

use crate::{
    app_prefs::Saved,
    state,
    support::{background, failure},
};
use anyhow::Result;
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output, Signal};
use nitfix_platform::{apps, defaults::Domain, process};
use serde_json::json;
use std::time::Duration;

/// Releasing the keys of a shortcut would wake the displays again.
const KEY_RELEASE: Duration = Duration::from_millis(800);
const TEXT_DRAG_KEY: &str = "NSDragAndDropTextDelay";
/// Milliseconds to hold the button before a text drag starts.
const NEVER: i64 = 100_000;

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

struct BlockTextDrag;

impl BlockTextDrag {
    fn file(&self) -> state::File {
        state::File::new(self.id().slug())
    }
}

impl Feature for BlockTextDrag {
    fn id(&self) -> FeatureId {
        FeatureId::BlockTextDrag
    }

    fn enable(&mut self, _host: &dyn Host) -> Result<()> {
        Saved::replace(&self.file(), &Domain::global(), TEXT_DRAG_KEY, Some(&json!(NEVER))).map(drop)
    }

    fn disable(&mut self, _host: &dyn Host) -> Result<()> {
        Saved::restore(&self.file(), &Domain::global(), TEXT_DRAG_KEY).map(drop)
    }
}

pub fn features() -> Vec<Box<dyn Feature>> {
    vec![Box::new(SleepDisplays), Box::new(ScreenSaver), Box::new(BlockTextDrag)]
}
