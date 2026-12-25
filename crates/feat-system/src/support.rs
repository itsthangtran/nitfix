//! What the actions here share: the `state` argument and work on another thread.

use anyhow::{Result, anyhow, bail};
use nitfix_core::{FeatureId, Host, Invocation, Output, Signal};
use nitfix_platform::system_panes::beep;
use serde_json::{Value, json};

const FAILED: &str = "failed";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Want {
    Get,
    Set(bool),
    Toggle,
}

impl Want {
    pub fn from(invocation: &Invocation) -> Result<Self> {
        match invocation.args.get("state") {
            None | Some(Value::Null) => Ok(Self::Toggle),
            Some(Value::Bool(on)) => Ok(Self::Set(*on)),
            Some(Value::String(state)) => match state.as_str() {
                "get" => Ok(Self::Get),
                "on" => Ok(Self::Set(true)),
                "off" => Ok(Self::Set(false)),
                "toggle" => Ok(Self::Toggle),
                other => bail!("Unknown state {other}. Use get, on, off or toggle"),
            },
            Some(_) => bail!("The state must be get, on, off or toggle"),
        }
    }

    /// The state to change to, or `None` when nothing has to change.
    pub fn target(self, now: bool) -> Option<bool> {
        match self {
            Self::Get => None,
            Self::Set(on) => (on != now).then_some(on),
            Self::Toggle => Some(!now),
        }
    }
}

pub fn text(text: impl Into<String>) -> Output {
    Output { text: Some(text.into()), ..Output::default() }
}

pub fn on_off(on: bool) -> Output {
    text(if on { "on" } else { "off" })
}

/// Runs a two-state action and reports the state it ends in.
pub fn toggle(invocation: &Invocation, now: bool, set: impl FnOnce(bool) -> Result<()>) -> Result<Output> {
    let target = Want::from(invocation)?.target(now);
    if let Some(on) = target {
        set(on)?;
    }
    Ok(on_off(target.unwrap_or(now)))
}

/// A preference as true or false. `defaults write` without a type stores text.
pub fn flag(value: Option<&Value>, unset: bool) -> bool {
    match value {
        Some(Value::Bool(on)) => *on,
        Some(Value::Number(number)) => number.as_f64() != Some(0.0),
        Some(Value::String(word)) => !matches!(word.to_ascii_lowercase().as_str(), "" | "0" | "false" | "no"),
        _ => unset,
    }
}

/// Does slow work on its own thread. A failure beeps and arrives as the signal [`failure`] reads.
pub fn background(host: &dyn Host, id: FeatureId, work: impl FnOnce() -> Result<()> + Send + 'static) -> Result<()> {
    let post = host.poster(id);
    std::thread::Builder::new().name(format!("nitfix-{}", id.slug())).spawn(move || {
        if let Err(error) = work() {
            beep();
            post(FAILED, json!(format!("{error:#}")));
        }
    })?;
    Ok(())
}

/// Turns the signal of a failed [`background`] job into an error, which the engine logs.
pub fn failure(signal: &Signal) -> Result<()> {
    match signal {
        Signal::Custom { name, data } if *name == FAILED => Err(anyhow!("{}", data.as_str().unwrap_or("failed"))),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(args: Value) -> Invocation {
        Invocation { args, ..Invocation::default() }
    }

    #[test]
    fn only_a_real_change_writes() -> Result<()> {
        for (args, now, writes, text) in [
            (json!({"state": "get"}), true, None, "on"),
            (json!({"state": "on"}), true, None, "on"),
            (json!({"state": "off"}), true, Some(false), "off"),
            (json!({"state": "toggle"}), false, Some(true), "on"),
            (Value::Null, true, Some(false), "off"),
        ] {
            let mut written = None;
            let output = toggle(&with(args), now, |on| {
                written = Some(on);
                Ok(())
            })?;
            assert_eq!((written, output.text.as_deref()), (writes, Some(text)));
        }
        assert!(toggle(&with(json!({"state": "maybe"})), false, |_| Ok(())).is_err());
        Ok(())
    }

    #[test]
    fn flags_accept_what_defaults_write_stores() {
        for off in [json!(false), json!(0), json!("false"), json!("NO")] {
            assert!(!flag(Some(&off), true), "{off}");
        }
        assert!(flag(Some(&json!("1")), false) && flag(None, true) && !flag(None, false));
    }
}
