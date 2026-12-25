//! Reading saved options and `args`, and building option controls.

use anyhow::{Result, bail};
use nitfix_core::settings::{Control, OptionSpec};
use nitfix_platform::{apps, paths};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub fn text<'a>(options: &'a Value, key: &str, default: &'a str) -> &'a str {
    options.get(key).and_then(Value::as_str).unwrap_or(default)
}

pub fn flag(options: &Value, key: &str, default: bool) -> bool {
    options.get(key).and_then(Value::as_bool).unwrap_or(default)
}

pub fn number(options: &Value, key: &str, default: f64) -> f64 {
    options.get(key).and_then(Value::as_f64).unwrap_or(default)
}

pub fn expand(path: &str) -> PathBuf {
    match path.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => paths::home().join(rest.trim_start_matches('/')),
        _ => PathBuf::from(path),
    }
}

pub fn folder(options: &Value, key: &str) -> Option<PathBuf> {
    Some(text(options, key, "")).filter(|path| !path.is_empty()).map(expand)
}

/// Bundle id of a chosen app, saved as an id or as the path of the app.
pub fn app(options: &Value, key: &str) -> Option<String> {
    let app = text(options, key, "");
    if app.contains('/') { apps::bundle_id(Path::new(app)) } else { Some(app.to_owned()).filter(|app| !app.is_empty()) }
}

pub fn switch(key: &str, label: &str, default: bool) -> OptionSpec {
    OptionSpec { key: key.into(), label: label.into(), control: Control::Switch { default } }
}

pub fn choice(key: &str, label: &str, default: &str, choices: &[(&str, &str)]) -> OptionSpec {
    let choices = choices.iter().map(|(id, label)| ((*id).into(), (*label).into())).collect();
    OptionSpec { key: key.into(), label: label.into(), control: Control::Choice { default: default.into(), choices } }
}

pub fn spec(key: &str, label: &str, control: Control) -> OptionSpec {
    OptionSpec { key: key.into(), label: label.into(), control }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Get,
    Set(bool),
    Toggle,
}

impl Request {
    /// Reads `args.state`. Without one the action toggles.
    pub fn read(args: &Value) -> Result<Self> {
        Ok(match args.get("state") {
            None | Some(Value::Null) => Self::Toggle,
            Some(Value::String(state)) => match state.as_str() {
                "get" => Self::Get,
                "on" => Self::Set(true),
                "off" => Self::Set(false),
                "toggle" => Self::Toggle,
                other => bail!("Unknown state \"{other}\""),
            },
            Some(_) => bail!("The state must be text"),
        })
    }

    /// The state to change to, or `None` to only report the current one.
    pub fn target(self, now: bool) -> Option<bool> {
        match self {
            Self::Get => None,
            Self::Set(on) => Some(on),
            Self::Toggle => Some(!now),
        }
    }
}

pub fn on_off(on: bool) -> nitfix_core::Output {
    nitfix_core::Output { text: Some(if on { "on" } else { "off" }.into()), ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn requests_follow_the_state_argument() -> Result<()> {
        assert_eq!(Request::read(&Value::Null)?.target(true), Some(false));
        assert_eq!(Request::read(&json!({"state": "toggle"}))?.target(false), Some(true));
        assert_eq!(Request::read(&json!({"state": "on"}))?.target(true), Some(true));
        assert_eq!(Request::read(&json!({"state": "get"}))?.target(true), None);
        assert!(Request::read(&json!({"state": "maybe"})).is_err());
        assert!(Request::read(&json!({"state": true})).is_err());
        Ok(())
    }

    #[test]
    fn only_the_own_home_folder_is_expanded() {
        assert_eq!(expand("~/Pictures"), paths::home().join("Pictures"));
        assert_eq!(expand("~"), paths::home());
        assert_eq!(expand("~other/x"), PathBuf::from("~other/x"));
        assert_eq!(expand("/a/~b"), PathBuf::from("/a/~b"));
    }
}
