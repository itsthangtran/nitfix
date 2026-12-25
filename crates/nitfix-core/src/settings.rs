use crate::{FeatureId, Key, Mods};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Hotkey {
    pub key: Key,
    pub mods: Mods,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hotkey: Option<Hotkey>,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub options: Value,
}

/// Saved as `settings.json`. A missing entry means off.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub features: BTreeMap<FeatureId, Entry>,
}

/// One option control. `key` indexes the feature's options object.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OptionSpec {
    pub key: String,
    pub label: String,
    pub control: Control,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Control {
    Switch { default: bool },
    Choice { default: String, choices: Vec<(String, String)> },
    Number { default: f64, min: f64, max: f64, step: f64, unit: String },
    Text { default: String },
    Folder,
    FolderList,
    App,
    AppList,
    Hotkey,
}
