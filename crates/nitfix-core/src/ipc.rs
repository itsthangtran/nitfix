//! Newline-delimited JSON over `~/Library/Application Support/Nitfix/nitfix.sock`.
//! One request per connection, one response, then close.

use crate::{
    FeatureId, Output,
    settings::{Hotkey, OptionSpec},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const SOCKET: &str = "Library/Application Support/Nitfix/nitfix.sock";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum Request {
    Ping,
    List,
    Enable {
        id: FeatureId,
        on: bool,
    },
    SetOptions {
        id: FeatureId,
        options: Value,
    },
    SetHotkey {
        id: FeatureId,
        hotkey: Option<Hotkey>,
    },
    Run {
        id: FeatureId,
    },
    /// Asks an action with two states whether it is on, without running it.
    State {
        id: FeatureId,
    },
    Permissions,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum Response {
    Ok,
    Pong {
        version: String,
        pid: u32,
    },
    Features {
        features: Vec<FeatureState>,
    },
    Output {
        output: Output,
    },
    /// `None` when the feature has no two states.
    State {
        on: Option<bool>,
    },
    Permissions {
        granted: Vec<crate::Permission>,
        missing: Vec<crate::Permission>,
    },
    Error {
        message: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FeatureState {
    pub id: FeatureId,
    pub enabled: bool,
    pub hotkey: Option<Hotkey>,
    pub options: Value,
    pub specs: Vec<OptionSpec>,
    /// Why an enabled feature is not running.
    pub problem: Option<String>,
}
