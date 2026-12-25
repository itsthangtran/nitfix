//! Clears the lists behind the Recent Items menu.

use crate::support::{background, failure};
use anyhow::Result;
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output, Signal};
use nitfix_platform::recent_items;

pub struct ClearRecents;

impl Feature for ClearRecents {
    fn id(&self) -> FeatureId {
        FeatureId::ClearRecentItems
    }

    fn on_signal(&mut self, signal: &Signal, _host: &dyn Host) -> Result<()> {
        failure(signal)
    }

    /// The service may need a moment to start, so the engine does not wait for it.
    fn run(&mut self, _invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        background(host, self.id(), recent_items::clear)?;
        Ok(Output::default())
    }
}
