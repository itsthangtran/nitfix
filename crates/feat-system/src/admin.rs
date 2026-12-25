//! Actions macOS only allows after an administrator password.

use crate::{
    state,
    support::{background, failure, text, toggle},
};
use anyhow::{Result, bail};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output, Signal};
use nitfix_platform::process::{self, ScriptError};
use std::{collections::BTreeMap, time::Duration};

const PROMPT_TIMEOUT: Duration = Duration::from_secs(300);
const TOOL_TIMEOUT: Duration = Duration::from_secs(5);
const SCRIPT: &str =
    "on run argv\ndo shell script (item 1 of argv) with prompt (item 2 of argv) with administrator privileges\nend run";

/// Shows the standard password prompt, so call it from a worker thread. False when cancelled.
fn as_admin(command: &str, reason: &str) -> Result<bool> {
    match process::osascript(SCRIPT, &[command, reason], PROMPT_TIMEOUT) {
        Ok(_) => Ok(true),
        Err(ScriptError::Cancelled) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

const BATTERY: &str = "-b";
const LOW: u8 = 1;

/// The value of each power source, by the `pmset` flag that sets it.
type Sources = BTreeMap<String, u8>;

#[derive(Debug, Default, PartialEq)]
struct Power {
    /// The setting this Mac uses. Models with High Power Mode have `powermode`.
    key: Option<&'static str>,
    sources: Sources,
}

/// Reads `pmset -g custom`, which lists the settings of each power source.
fn parse(report: &str) -> Power {
    let mut power = Power::default();
    let mut source = None;
    for line in report.lines() {
        if !line.starts_with(char::is_whitespace) {
            source = match line.split_whitespace().next() {
                Some("Battery") => Some(BATTERY),
                Some("AC") => Some("-c"),
                Some("UPS") => Some("-u"),
                _ => None,
            };
        }
        let mut words = line.split_whitespace();
        let key = match words.next() {
            Some("lowpowermode") => "lowpowermode",
            Some("powermode") => "powermode",
            _ => continue,
        };
        if let Some(source) = source
            && let Some(value) = words.next().and_then(|value| value.parse().ok())
        {
            power.key = Some(key);
            power.sources.insert(source.to_owned(), value);
        }
    }
    power
}

fn is_low(sources: &Sources) -> bool {
    !sources.is_empty() && sources.values().all(|value| *value == LOW)
}

/// Turns Low Power Mode on everywhere, or gives each source of `now` its `saved` value back.
fn command(key: &str, now: &Sources, saved: &Sources, on: bool) -> String {
    if on {
        return format!("/usr/bin/pmset -a {key} {LOW}");
    }
    let mut back: Sources =
        now.keys().map(|source| (source.clone(), saved.get(source).copied().unwrap_or(0))).collect();
    if is_low(&back) {
        back.values_mut().for_each(|value| *value = 0);
    }
    let commands: Vec<_> =
        back.iter().map(|(source, value)| format!("/usr/bin/pmset {source} {key} {value}")).collect();
    commands.join(" && ")
}

/// Changes the mode with `admin`, which says whether the user agreed.
fn switch(
    file: &state::File,
    key: &str,
    now: &Sources,
    on: bool,
    admin: impl FnOnce(&str) -> Result<bool>,
) -> Result<()> {
    let command = command(key, now, &file.load().unwrap_or_default(), on);
    if on {
        file.save(now)?;
    }
    let agreed = admin(&command)?;
    if agreed != on {
        file.save(&Sources::new())?;
    }
    Ok(())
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
        let Power { key: Some(key), sources } = power else { bail!("Low Power Mode needs a Mac with a battery") };
        if !sources.contains_key(BATTERY) {
            bail!("Low Power Mode needs a Mac with a battery");
        }
        toggle(invocation, is_low(&sources), |on| {
            let file = state::File::new(self.id().slug());
            background(host, self.id(), move || {
                switch(&file, key, &sources, on, |command| as_admin(command, "Nitfix wants to change Low Power Mode."))
            })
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
            .map(drop)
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
        let both = parse("Battery Power:\n lowpowermode         1\n sleep 1\nAC Power:\n lowpowermode         1\n");
        assert_eq!((both.key, is_low(&both.sources)), (Some("lowpowermode"), true));
        let one = parse("Battery Power:\n powermode 1\nAC Power:\n powermode 2\n");
        assert_eq!((one.key, is_low(&one.sources)), (Some("powermode"), false));
        assert_eq!(parse("AC Power:\n displaysleep 10\n"), Power::default());
        assert!(!is_low(&Sources::new()));
    }

    #[test]
    fn turning_low_power_off_restores_each_source() -> Result<()> {
        let folder = std::env::temp_dir().join(format!("nitfix-power-{}", std::process::id()));
        let file = || state::File::at(&folder, "power");
        let mixed = parse("Battery Power:\n powermode 1\nAC Power:\n powermode 2\n").sources;
        let low = parse("Battery Power:\n powermode 1\nAC Power:\n powermode 1\n").sources;
        let run = |now: &Sources, on, agreed| -> Result<String> {
            let mut command = String::new();
            switch(&file(), "powermode", now, on, |line| {
                line.clone_into(&mut command);
                Ok(agreed)
            })?;
            Ok(command)
        };
        let plain = "/usr/bin/pmset -b powermode 0 && /usr/bin/pmset -c powermode 0";
        let restored = "/usr/bin/pmset -b powermode 1 && /usr/bin/pmset -c powermode 2";
        // The mode was turned on elsewhere, or the password prompt was cancelled.
        assert_eq!(run(&low, false, true)?, plain);
        run(&mixed, true, false)?;
        assert_eq!(run(&low, false, true)?, plain);

        assert_eq!(run(&mixed, true, true)?, "/usr/bin/pmset -a powermode 1");
        assert_eq!(run(&low, false, false)?, restored);
        assert_eq!(run(&low, false, true)?, restored);
        assert_eq!(run(&low, false, true)?, plain);
        std::fs::remove_dir_all(&folder)?;
        Ok(())
    }
}
