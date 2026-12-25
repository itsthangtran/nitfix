//! Newline-delimited JSON over `~/Library/Application Support/Nitfix/nitfix.sock`.
//! One request per connection, one response, then close.

use crate::{
    FeatureId, Invocation, Output,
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
        #[serde(default)]
        invocation: Invocation,
    },
    FinderMenu {
        invocation: Invocation,
    },
    /// Runs a menu entry returned by `FinderMenu`.
    FinderPick {
        id: FeatureId,
        #[serde(default)]
        arg: Value,
        invocation: Invocation,
    },
    Permissions,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum Response {
    Ok,
    Pong { version: String, pid: u32 },
    Features { features: Vec<FeatureState> },
    Output { output: Output },
    Menu { entries: Vec<MenuEntry> },
    Permissions { granted: Vec<crate::Permission>, missing: Vec<crate::Permission> },
    Error { message: String },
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

/// A Finder context menu row. `children` makes it a submenu; `arg` returns in `FinderPick`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MenuEntry {
    pub id: FeatureId,
    pub title: String,
    #[serde(default)]
    pub arg: Value,
    /// SF Symbol name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<MenuEntry>,
}
