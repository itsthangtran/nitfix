//! Actions macOS only allows after an administrator password.

use crate::support::{background, failure, text, toggle};
use anyhow::{Result, bail};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output, Signal};
use nitfix_platform::process::{self, ScriptError};
use std::time::Duration;

const PROMPT_TIMEOUT: Duration = Duration::from_secs(300);
const TOOL_TIMEOUT: Duration = Duration::from_secs(5);
const SCRIPT: &str =
    "on run argv\ndo shell script (item 1 of argv) with prompt (item 2 of argv) with administrator privileges\nend run";

/// Shows the standard password prompt, so call it from a worker thread. Cancelling is no error.
fn as_admin(command: &str, reason: &str) -> Result<()> {
    match process::osascript(SCRIPT, &[command, reason], PROMPT_TIMEOUT) {
        Ok(_) | Err(ScriptError::Cancelled) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

#[derive(Debug, PartialEq)]
struct Power {
    battery: bool,
    /// The setting this Mac uses. Models with High Power Mode have `powermode`.
    key: Option<&'static str>,
    low: bool,
}

/// Reads `pmset -g custom`, which lists the settings of each power source.
fn parse(report: &str) -> Power {
    let mut power = Power { battery: false, key: None, low: true };
    for line in report.lines() {
        if line.starts_with("Battery Power") {
            power.battery = true;
        }
        let mut words = line.split_whitespace();
        let key = match words.next() {
            Some("lowpowermode") => "lowpowermode",
            Some("powermode") => "powermode",
            _ => continue,
        };
        power.key = Some(key);
        power.low &= words.next() == Some("1");
    }
    power.low &= power.key.is_some();
    power
}

struct LowPower;

impl Feature for LowPower {
    fn id(&self) -> FeatureId {
        FeatureId::LowPowerToggle
    }

    fn on_signal(&mut self, signal: &Signal, _host: &dyn Host) -> Result<()> {
        failure(signal)
    }

    /// Answers with the state it asked for; the change happens once the password is entered.
    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        let power = parse(&process::run("/usr/bin/pmset", &["-g", "custom"], TOOL_TIMEOUT)?);
        let Some(key) = power.key.filter(|_| power.battery) else {
            bail!("Low Power Mode needs a Mac with a battery");
        };
        toggle(invocation, power.low, |on| {
            let command = format!("/usr/bin/pmset -a {key} {}", u8::from(on));
            background(host, self.id(), move || as_admin(&command, "Nitfix wants to change Low Power Mode."))
        })
    }
}

struct FlushDns;

impl Feature for FlushDns {
    fn id(&self) -> FeatureId {
        FeatureId::FlushDns
    }

    fn on_signal(&mut self, signal: &Signal, _host: &dyn Host) -> Result<()> {
        failure(signal)
    }

    fn run(&mut self, _invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        background(host, self.id(), || {
            as_admin(
                "/usr/bin/dscacheutil -flushcache && /usr/bin/killall -HUP mDNSResponder",
                "Nitfix wants to clear the DNS cache.",
            )
        })?;
        Ok(text("Waiting for an administrator password"))
    }
}

pub fn features() -> Vec<Box<dyn Feature>> {
    vec![Box::new(LowPower), Box::new(FlushDns)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_power_counts_only_when_every_source_uses_it() {
        let both = "Battery Power:\n lowpowermode         1\n sleep 1\nAC Power:\n lowpowermode         1\n";
        assert_eq!(parse(both), Power { battery: true, key: Some("lowpowermode"), low: true });
        let one = "Battery Power:\n powermode 1\nAC Power:\n powermode 2\n";
        assert_eq!(parse(one), Power { battery: true, key: Some("powermode"), low: false });
        let desktop = "AC Power:\n displaysleep 10\n";
        assert_eq!(parse(desktop), Power { battery: false, key: None, low: false });
    }
}
