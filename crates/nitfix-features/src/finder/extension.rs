//! Turns on the Finder extension that shows the menu items.

use anyhow::{Result, bail};
use nitfix_platform::{log, process};
use std::{
    sync::{Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

const TOOL: &str = "/usr/bin/pluginkit";
const TIMEOUT: Duration = Duration::from_secs(10);
const EXTENSION: &str = "io.github.itsthangtran.nitfix.finder";
/// Many items turn on together at launch, and one look serves them all.
const FRESH: Duration = Duration::from_secs(5);
/// Finder starts the extension within a second of the app being installed.
const START_TIME: Duration = Duration::from_secs(3);

/// The user's choice in the words `pluginkit` takes: `use`, `ignore`, or `default` before any
/// choice. `None` when macOS does not know the extension.
fn parse_election(listing: &str) -> Option<&'static str> {
    let is_ours = |line: &&str| {
        let id = line.trim_start_matches(['+', '-', '!', '=', '?', ' ', '\t']).strip_prefix(EXTENSION);
        id.is_some_and(|rest| rest.starts_with('('))
    };
    Some(match listing.lines().find(is_ours)?.chars().next()? {
        '+' => "use",
        '-' => "ignore",
        _ => "default",
    })
}

fn elect(election: &str) -> Result<()> {
    process::run(TOOL, &["-e", election, "-i", EXTENSION], TIMEOUT).map(|_| ())
}

/// macOS leaves a new Finder extension off, so its items would never show up. Turning on an item
/// turns it on, unless the user has turned it off in System Settings.
pub fn turn_on() -> Result<()> {
    static READY: Mutex<Option<Instant>> = Mutex::new(None);
    let mut ready = READY.lock().unwrap_or_else(PoisonError::into_inner);
    if ready.is_some_and(|at| at.elapsed() < FRESH) {
        return Ok(());
    }
    match parse_election(&process::run(TOOL, &["-m", "-i", EXTENSION], TIMEOUT)?) {
        Some("use") => {
            thread::Builder::new().name("nitfix-finder-extension".into()).spawn(revive)?;
        }
        Some("default") => elect("use")?,
        // The window says so, and the items show up as soon as the user turns it on.
        Some(_) => log::error(format_args!("the Finder extension is turned off in System Settings")),
        None => {
            bail!("macOS does not know the Nitfix Finder extension yet. Move Nitfix to Applications and open it again.")
        }
    }
    *ready = Some(Instant::now());
    Ok(())
}

/// After an update Finder sometimes stops the old extension and never starts the new one, although
/// it is still on. Choosing it again makes Finder start it.
fn revive() {
    thread::sleep(START_TIME);
    if process::run("/usr/bin/pgrep", &["-x", "NitfixFinder"], TIMEOUT).is_ok() {
        return;
    }
    if let Err(error) = elect("ignore").and_then(|()| elect("use")) {
        log::error(format_args!("the Finder extension did not start: {error:#}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listings_show_the_user_choice() {
        let line = |sign| format!("+    {EXTENSION}.other(1.0)\n{sign}    {EXTENSION}(1.0)\n");
        assert_eq!(parse_election(&line('+')), Some("use"));
        assert_eq!(parse_election(&line('-')), Some("ignore"));
        assert_eq!(parse_election(&line(' ')), Some("default"));
        assert_eq!(parse_election(&format!("+    {EXTENSION}.other(1.0)\n")), None);
    }
}
