//! Keeps the Mac awake from the menu.

use anyhow::Result;
use nitfix_core::{Feature, FeatureId, Host, Output};
use nitfix_platform::power::{self, Awake};

#[derive(Default)]
pub struct KeepAwake {
    session: Option<Awake>,
}

impl Feature for KeepAwake {
    fn id(&self) -> FeatureId {
        FeatureId::KeepAwake
    }

    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        self.session = None;
        Ok(())
    }

    fn run(&mut self, _: &dyn Host) -> Result<Output> {
        self.session = if self.session.is_none() { Some(power::keep_awake()?) } else { None };
        Ok(Output::default())
    }

    fn state(&self) -> Result<Option<bool>> {
        Ok(Some(self.session.is_some()))
    }
}
