use crate::{FeatureId, InputFilter};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

/// Facts about the Mac that features react to. Delivered on the engine thread.
#[derive(Clone, Debug, PartialEq)]
pub enum Signal {
    AppLaunched {
        bundle: String,
        pid: i32,
    },
    AppActivated {
        bundle: String,
        pid: i32,
    },
    AppHidden {
        bundle: String,
        pid: i32,
    },
    AppTerminated {
        bundle: String,
        pid: i32,
    },
    DidWake,
    ScreenUnlocked,
    /// A `Host::wake_after` timer fired.
    Timer {
        token: u64,
    },
    /// Posted by this feature's own input filter. [`crate::message::read`] gives it its type back.
    Custom(Value),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Output {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// What the engine offers a running feature.
pub trait Host {
    fn add_filter(&self, id: FeatureId, filter: Box<dyn InputFilter>);
    fn remove_filters(&self, id: FeatureId);
    /// Sender for filters and worker threads. Features use [`crate::message::poster`], which keeps the type.
    fn poster(&self, id: FeatureId) -> Box<dyn Fn(Value) + Send + Sync>;
    fn wake_after(&self, id: FeatureId, delay: Duration, token: u64);
    /// This feature's saved options. `Null` until the user changes one.
    fn options(&self, id: FeatureId) -> Value;
}

pub trait Feature: Send {
    fn id(&self) -> FeatureId;

    /// Called when the switch turns on, at launch, and after an option changes. Idempotent.
    fn enable(&mut self, _host: &dyn Host) -> Result<()> {
        Ok(())
    }

    /// Restores every system setting `enable` changed. Idempotent.
    fn disable(&mut self, _host: &dyn Host) -> Result<()> {
        Ok(())
    }

    fn on_signal(&mut self, _signal: &Signal, _host: &dyn Host) -> Result<()> {
        Ok(())
    }

    fn run(&mut self, _host: &dyn Host) -> Result<Output> {
        bail!("{} is not an action", self.id().slug())
    }

    /// Whether an action with two states is on now. `None` for every other feature. The menu asks each time it
    /// opens, also without the permissions of the feature.
    fn state(&self) -> Result<Option<bool>> {
        Ok(None)
    }

    /// Option controls shown under the feature in Settings.
    fn option_specs(&self) -> Vec<crate::settings::OptionSpec> {
        Vec::new()
    }
}
