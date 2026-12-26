//! Ejects every external disk.

use crate::finder::in_background;
use anyhow::{Result, bail};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output};
use nitfix_platform::eject;
use std::{path::Path, thread, time::Duration};

const TRIES: usize = 4;
const PAUSE: Duration = Duration::from_secs(2);

pub struct EjectAll;

impl Feature for EjectAll {
    fn id(&self) -> FeatureId {
        FeatureId::EjectAllDisks
    }

    fn run(&mut self, _invocation: &Invocation, _host: &dyn Host) -> Result<Output> {
        in_background(self.id(), eject_all)?;
        Ok(Output::default())
    }
}

fn eject_all() -> Result<()> {
    let volumes = eject::volumes();
    if volumes.is_empty() {
        bail!("No external disk is connected");
    }
    let mut failed = Vec::new();
    for volume in volumes {
        if let Err(problem) = eject_one(&volume) {
            failed.push(format!("{}: {problem:#}", volume.file_name().unwrap_or_default().to_string_lossy()));
        }
    }
    if failed.is_empty() { Ok(()) } else { bail!(failed.join("\n")) }
}

fn eject_one(volume: &Path) -> Result<()> {
    let mut last = Ok(());
    for attempt in 0..TRIES {
        // An earlier partition of the same disk may have taken this one along.
        if !eject::volumes().iter().any(|mounted| mounted == volume) {
            return Ok(());
        }
        last = eject::unmount(volume);
        if last.is_ok() {
            return last;
        }
        if attempt == 0 {
            // A backup holds its disk until it has stopped.
            eject::stop_backup()?;
        }
        if attempt + 1 < TRIES {
            thread::sleep(PAUSE);
        }
    }
    last
}
