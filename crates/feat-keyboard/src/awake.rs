//! Keeps the Mac awake from the menu.

use anyhow::Result;
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output};
use nitfix_platform::power::{self, Awake};
use serde_json::{Value, json};

#[derive(Default)]
pub struct KeepAwake {
    session: Option<Awake>,
}

impl KeepAwake {
    /// Tells the menu what runs. A session with another process id is from before a crash.
    fn set(&mut self, session: Option<Awake>, host: &dyn Host) {
        self.session = session;
        let shown = if self.session.is_some() { json!({ "pid": std::process::id() }) } else { Value::Null };
        host.set_options(self.id(), json!({ "session": shown }));
    }
}

impl Feature for KeepAwake {
    fn id(&self) -> FeatureId {
        FeatureId::KeepAwake
    }

    fn disable(&mut self, host: &dyn Host) -> Result<()> {
        if self.session.is_some() {
            self.set(None, host);
        }
        Ok(())
    }

    fn run(&mut self, _: &Invocation, host: &dyn Host) -> Result<Output> {
        let next = if self.session.is_none() { Some(power::keep_awake(true)?) } else { None };
        self.set(next, host);
        Ok(Output::default())
    }
}
