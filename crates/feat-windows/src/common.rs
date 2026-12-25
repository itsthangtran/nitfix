//! Options, background work and the `state` argument, shared by every feature here.

use anyhow::{Result, bail};
use nitfix_core::{
    FeatureId, Host, Invocation, Kind, Output,
    settings::{Control, OptionSpec},
};
use nitfix_platform::{apps, log, panels};
use serde_json::Value;
use std::path::Path;

pub const FINDER: &str = "com.apple.finder";

/// A feature's saved options with defaults for everything the person never changed.
#[derive(Clone, Default)]
pub struct Options(Value);

impl Options {
    pub fn load(host: &dyn Host, id: FeatureId) -> Self {
        Self(host.options(id))
    }

    #[cfg(test)]
    pub fn from(value: Value) -> Self {
        Self(value)
    }

    pub fn get(&self, key: &str) -> &Value {
        self.0.get(key).unwrap_or(&Value::Null)
    }

    pub fn flag(&self, key: &str, default: bool) -> bool {
        self.get(key).as_bool().unwrap_or(default)
    }

    pub fn number(&self, key: &str, default: f64) -> f64 {
        self.get(key).as_f64().unwrap_or(default)
    }

    pub fn text<'a>(&'a self, key: &str, default: &'a str) -> &'a str {
        self.get(key).as_str().filter(|text| !text.is_empty()).unwrap_or(default)
    }

    /// The highest number of a non-empty option such as `app-3`.
    pub fn rows(&self, prefix: &str) -> usize {
        let used = |(key, value): (&String, &Value)| {
            if value.is_null() || value == "" {
                return None;
            }
            key.strip_prefix(prefix)?.parse().ok()
        };
        self.0.as_object().and_then(|options| options.iter().filter_map(used).max()).unwrap_or(0).min(100)
    }

    pub fn app(&self, key: &str) -> Option<String> {
        app_id(self.get(key))
    }

    pub fn apps(&self, key: &str) -> Vec<String> {
        self.get(key).as_array().map(|apps| apps.iter().filter_map(app_id).collect()).unwrap_or_default()
    }
}

/// The bundle id behind an app option, which may hold a bundle id or the path of an app.
pub fn app_id(value: &Value) -> Option<String> {
    let text = value.as_str().or_else(|| value.get("bundle")?.as_str())?;
    if text.contains('/') { apps::bundle_id(Path::new(text)) } else { (!text.is_empty()).then(|| text.to_owned()) }
}

fn spec(key: &str, label: &str, control: Control) -> OptionSpec {
    OptionSpec { key: key.into(), label: label.into(), control }
}

pub fn switch(key: &str, label: &str, default: bool) -> OptionSpec {
    spec(key, label, Control::Switch { default })
}

pub fn choice(key: &str, label: &str, default: &str, choices: &[(&str, &str)]) -> OptionSpec {
    let choices = choices.iter().map(|(value, label)| ((*value).into(), (*label).into())).collect();
    spec(key, label, Control::Choice { default: default.into(), choices })
}

pub fn number(key: &str, label: &str, default: f64, (min, max, step): (f64, f64, f64), unit: &str) -> OptionSpec {
    spec(key, label, Control::Number { default, min, max, step, unit: unit.into() })
}

pub fn app(key: &str, label: &str) -> OptionSpec {
    spec(key, label, Control::App)
}

pub fn app_list(key: &str, label: &str) -> OptionSpec {
    spec(key, label, Control::AppList)
}

pub fn hotkey(key: &str, label: &str) -> OptionSpec {
    spec(key, label, Control::Hotkey)
}

/// What `args.state` asks of something that can be on or off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    Get,
    On,
    Off,
    Toggle,
}

impl Want {
    pub fn read(invocation: &Invocation) -> Result<Self> {
        Ok(match invocation.args.get("state").and_then(Value::as_str) {
            None | Some("toggle") => Self::Toggle,
            Some("get") => Self::Get,
            Some("on") => Self::On,
            Some("off") => Self::Off,
            Some(other) => bail!("{other} is not get, on, off or toggle"),
        })
    }

    pub fn apply(self, now: bool) -> bool {
        match self {
            Self::Get => now,
            Self::On => true,
            Self::Off => false,
            Self::Toggle => !now,
        }
    }
}

pub fn state(on: bool) -> Output {
    Output { text: Some(if on { "on" } else { "off" }.into()), ..Output::default() }
}

/// Runs work that may wait for other apps or the person on its own thread. The person asked for an
/// action, so its failure is shown; a behavior only writes a log line.
pub fn background(id: FeatureId, work: impl FnOnce() -> Result<()> + Send + 'static) {
    let started = std::thread::Builder::new().name(id.slug().into()).spawn(move || {
        if let Err(error) = work() {
            log::error(format_args!("{}: {error:#}", id.slug()));
            if id.descriptor().kind == Kind::Action {
                panels::failure(&format!("{} did not work", id.descriptor().title), &error);
            }
        }
    });
    if let Err(error) = started {
        log::error(format_args!("{}: {error}", id.slug()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn options_fall_back_when_missing_or_of_another_type() {
        let options = Options::from(
            json!({"flag": "yes", "count": 5, "mode": "", "apps": ["com.a", "", 3, {"bundle": "com.b"}]}),
        );
        assert!(options.flag("flag", true));
        assert_eq!(options.number("count", 1.0), 5.0);
        assert_eq!(options.text("mode", "hide"), "hide");
        assert_eq!(options.apps("apps"), ["com.a", "com.b"]);
        assert!(Options::default().apps("apps").is_empty());
    }

    #[test]
    fn state_argument_defaults_to_toggle_and_rejects_typos() -> Result<()> {
        let with = |state: Value| Want::read(&Invocation { args: json!({"state": state}), ..Invocation::default() });
        assert!(Want::read(&Invocation::default())?.apply(false));
        assert!(!with(json!("off"))?.apply(true));
        assert!(with(json!("get"))?.apply(true));
        assert!(with(json!("enable")).is_err());
        Ok(())
    }
}
