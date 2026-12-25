use crate::{FeatureId, InputFilter};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{path::PathBuf, time::Duration};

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
    AppDeactivated {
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
    VolumeMounted {
        path: PathBuf,
    },
    WillSleep,
    DidWake,
    ScreenLocked,
    ScreenUnlocked,
    PasteboardChanged {
        count: i64,
    },
    /// A path changed under a directory passed to `Host::watch`.
    PathChanged {
        path: PathBuf,
    },
    /// A `Host::wake_after` timer fired.
    Timer {
        token: u64,
    },
    /// Posted by this feature's own input filter.
    Custom {
        name: &'static str,
        data: Value,
    },
}

/// A request to run a feature once.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Invocation {
    #[serde(default)]
    pub paths: Vec<PathBuf>,
    /// Folder whose empty area was clicked, for Finder items.
    #[serde(default)]
    pub container: Option<PathBuf>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub args: Value,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Output {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<PathBuf>,
}

pub enum FilterSlot {
    /// Sees events first. Only the hyper key and input locks.
    Early,
    Normal,
}

/// What the engine offers a running feature.
pub trait Host {
    fn add_filter(&self, id: FeatureId, slot: FilterSlot, filter: Box<dyn InputFilter>);
    fn remove_filters(&self, id: FeatureId);
    /// Cloneable sender for filters and worker threads. Arrives as `Signal::Custom`.
    fn poster(&self, id: FeatureId) -> Box<dyn Fn(&'static str, Value) + Send + Sync>;
    fn wake_after(&self, id: FeatureId, delay: Duration, token: u64);
    fn watch(&self, id: FeatureId, dir: PathBuf);
    fn unwatch(&self, id: FeatureId);
    /// This feature's saved options. `Null` until the user changes one.
    fn options(&self, id: FeatureId) -> Value;
    fn set_options(&self, id: FeatureId, value: Value);
    /// Runs another feature's action.
    fn invoke(&self, id: FeatureId, invocation: Invocation);
    /// Flips a switch as if the user did, and saves it. Takes effect after the current call
    /// returns, so a feature may turn itself off from any of its methods.
    fn set_enabled(&self, id: FeatureId, on: bool);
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

    /// The engine answers `args.state` (`get`, `on`, `off`, `toggle`) of behaviors itself.
    fn run(&mut self, _invocation: &Invocation, _host: &dyn Host) -> Result<Output> {
        bail!("{} is not an action", self.id().slug())
    }

    /// Finder items only: the entries to show for a selection. Empty hides the item.
    fn finder_entries(&mut self, _invocation: &Invocation, _host: &dyn Host) -> Vec<crate::ipc::MenuEntry> {
        Vec::new()
    }

    /// Option controls shown under the feature in Settings.
    fn option_specs(&self) -> Vec<crate::settings::OptionSpec> {
        Vec::new()
    }
}
