//! Cleaning mode and Cat mode. Both lock all input; only the first one blacks out the screen.

use anyhow::Result;
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output};
use nitfix_platform::input_lock::InputLock;
use std::time::Duration;

const MINUTE: Duration = Duration::from_secs(60);

pub struct LockMode {
    black: bool,
    lock: Option<InputLock>,
}

impl LockMode {
    pub fn cleaning() -> Self {
        Self { black: true, lock: None }
    }

    pub fn cat() -> Self {
        Self { black: false, lock: None }
    }
}

impl Feature for LockMode {
    fn id(&self) -> FeatureId {
        if self.black { FeatureId::CleaningMode } else { FeatureId::CatMode }
    }

    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        self.lock = None;
        Ok(())
    }

    fn run(&mut self, _: &Invocation, _: &dyn Host) -> Result<Output> {
        let (text, limit) = if self.black {
            ("Press Command six times to finish.\nEnds by itself after 10 minutes.", 10 * MINUTE)
        } else {
            ("Cat mode is on. Press Command six times to finish.", 120 * MINUTE)
        };
        self.lock = Some(InputLock::start(self.black, text.into(), limit)?);
        Ok(Output::default())
    }
}
