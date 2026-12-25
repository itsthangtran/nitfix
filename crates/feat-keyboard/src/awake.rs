//! Keeps the Mac awake from the menu.

use crate::util::{self, Request};
use anyhow::Result;
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output, settings::OptionSpec};
use nitfix_platform::power::{self, Awake};
use serde_json::{Value, json};

#[derive(Default)]
pub struct KeepAwake {
    /// The assertion and whether it keeps the display on.
    session: Option<(Awake, bool)>,
}

/// Whether to keep the display on: `args.display` wins, and `args.option` flips the setting once.
fn wants_display(options: &Value, args: &Value) -> bool {
    let setting = util::flag(options, "display", true);
    args.get("display").and_then(Value::as_bool).unwrap_or(setting != util::flag(args, "option", false))
}

impl KeepAwake {
    /// Tells the menu what runs. A session with another process id is from before a crash.
    fn publish(&self, host: &dyn Host) {
        let mut options = host.options(self.id());
        if !options.is_object() {
            options = json!({});
        }
        options["session"] = match &self.session {
            Some((_, display)) => json!({ "pid": std::process::id(), "display": display }),
            None => Value::Null,
        };
        host.set_options(self.id(), options);
    }
}

impl Feature for KeepAwake {
    fn id(&self) -> FeatureId {
        FeatureId::KeepAwake
    }

    fn disable(&mut self, host: &dyn Host) -> Result<()> {
        if self.session.take().is_some() {
            self.publish(host);
        }
        Ok(())
    }

    /// `{"state": "mode"}` answers `off`, `display` or `system`.
    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        let mode = self.session.as_ref().map(|(_, display)| *display);
        if invocation.args.get("state").and_then(Value::as_str) == Some("mode") {
            return Ok(util::say(match mode {
                None => "off",
                Some(true) => "display",
                Some(false) => "system",
            }));
        }
        match util::request(invocation, mode.is_some())? {
            Request::Get => return Ok(util::on_off(mode.is_some())),
            Request::Set(true) => {
                let display = wants_display(&host.options(self.id()), &invocation.args);
                if mode != Some(display) {
                    self.session = Some((power::keep_awake(display)?, display));
                    self.publish(host);
                }
            }
            Request::Set(false) if mode.is_some() => {
                self.session = None;
                self.publish(host);
            }
            Request::Set(false) => {}
        }
        Ok(util::on_off(self.session.is_some()))
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![
            util::switch("display", "Keep the display on", true),
            util::switch("active-icon", "Change the menu bar icon while active", false),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn option_flips_the_display_setting_for_one_session() {
        assert!(wants_display(&Value::Null, &Value::Null));
        assert!(!wants_display(&Value::Null, &json!({"option": true})));
        assert!(!wants_display(&json!({"display": false}), &Value::Null));
        assert!(wants_display(&json!({"display": false}), &json!({"option": true})));
        assert!(wants_display(&json!({"display": false}), &json!({"display": true})));
    }
}
