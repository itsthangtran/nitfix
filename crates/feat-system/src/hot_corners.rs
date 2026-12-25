//! Turns all hot corners off and back on. "On" means at least one corner has an action.

use crate::{
    panes,
    support::{background, failure, flag, toggle},
};
use anyhow::{Result, bail};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output, Signal};
use nitfix_platform::{
    defaults::{self, Domain},
    system_panes,
};
use serde_json::{Map, Value, json};

const CORNERS: [&str; 4] = ["wvous-tl-corner", "wvous-tr-corner", "wvous-bl-corner", "wvous-br-corner"];
/// The value System Settings writes for "-".
const NOTHING: i64 = 1;

type Corners = Map<String, Value>;

/// The corners that do something, by preference key.
fn active(read: impl Fn(&str) -> Result<Option<Value>>) -> Result<Corners> {
    let mut corners = Corners::new();
    for key in CORNERS {
        if let Some(action) = read(key)?.and_then(|value| value.as_i64()).filter(|action| *action > NOTHING) {
            corners.insert(key.into(), json!(action));
        }
    }
    Ok(corners)
}

/// Saved corners, without keys that are not corners.
fn saved(options: &Value) -> Corners {
    let saved = options.get("saved").and_then(Value::as_object).cloned().unwrap_or_default();
    saved.into_iter().filter(|(key, value)| CORNERS.contains(&key.as_str()) && value.is_i64()).collect()
}

fn write(corners: impl Iterator<Item = (String, Value)>) -> Result<()> {
    let dock = Domain::app("com.apple.dock");
    let mut changed = false;
    for (key, value) in corners {
        changed |= dock.write(&key, Some(&value))?;
    }
    if changed {
        defaults::restart("Dock");
    }
    Ok(())
}

pub struct HotCorners;

impl Feature for HotCorners {
    fn id(&self) -> FeatureId {
        FeatureId::HotCornersToggle
    }

    fn on_signal(&mut self, signal: &Signal, _host: &dyn Host) -> Result<()> {
        failure(signal)
    }

    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        if flag(invocation.args.get("configure"), false)
            || (invocation.args.is_null() && system_panes::option_clicked())
        {
            background(host, self.id(), panes::open_hot_corners)?;
            return Ok(Output::default());
        }
        let dock = Domain::app("com.apple.dock");
        let now = active(|key| dock.read(key))?;
        toggle(invocation, !now.is_empty(), |on| {
            if !on {
                // Saved first, so a crash in between loses nothing.
                host.set_options(self.id(), json!({"saved": now}));
                return write(now.keys().map(|key| (key.clone(), json!(NOTHING))));
            }
            let corners = saved(&host.options(self.id()));
            if corners.is_empty() {
                bail!("No hot corners are set up. Choose them in System Settings first");
            }
            write(corners.into_iter())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_corners_with_an_action_count() -> Result<()> {
        let found = active(|key| {
            Ok(match key {
                "wvous-tl-corner" => Some(json!(2)),
                "wvous-tr-corner" => Some(json!(1)),
                "wvous-bl-corner" => Some(json!(0)),
                _ => None,
            })
        })?;
        assert_eq!(Value::Object(found), json!({"wvous-tl-corner": 2}));
        Ok(())
    }

    #[test]
    fn saved_corners_ignore_foreign_keys() {
        let options = json!({"saved": {"wvous-br-corner": 14, "tilesize": 9, "wvous-tl-corner": "x"}});
        assert_eq!(Value::Object(saved(&options)), json!({"wvous-br-corner": 14}));
        assert!(saved(&Value::Null).is_empty());
    }
}
