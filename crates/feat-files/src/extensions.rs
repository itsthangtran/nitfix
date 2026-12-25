//! Reads and changes which app extensions macOS uses, as System Settings does.

use crate::jobs;
use anyhow::{Context, Result, bail};
use nitfix_platform::{log, process};
use std::{
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

const TOOL: &str = "/usr/bin/pluginkit";
const TIMEOUT: Duration = Duration::from_secs(10);
const FINDER: &str = "io.github.itsthangtran.nitfix.finder";
/// Many items turn on together at launch, and one look serves them all.
const FRESH: Duration = Duration::from_secs(5);
/// Finder starts the extension within a second of the app being installed.
const START_TIME: Duration = Duration::from_secs(3);

/// The user's choice in the words `pluginkit` takes: `use`, `ignore`, or `default` before any choice.
fn parse_election(listing: &str, id: &str) -> Option<&'static str> {
    let line = listing
        .lines()
        .find(|line| line.trim_start_matches(['+', '-', '!', '=', '?', ' ', '\t']).starts_with(&format!("{id}(")))?;
    Some(match line.chars().next()? {
        '+' => "use",
        '-' => "ignore",
        _ => "default",
    })
}

/// `None` when macOS does not know the extension.
fn find(id: &str) -> Result<Option<&'static str>> {
    Ok(parse_election(&process::run(TOOL, &["-m", "-i", id], TIMEOUT)?, id))
}

pub fn election(id: &str) -> Result<&'static str> {
    find(id)?.with_context(|| format!("{id} is not part of this macOS version"))
}

pub fn elect(id: &str, election: &str) -> Result<()> {
    process::run(TOOL, &["-e", election, "-i", id], TIMEOUT).map(|_| ())
}

/// macOS leaves a new Finder extension off, so its items would never show up. Turning on an item
/// turns it on, unless the user has turned it off in System Settings.
pub fn use_finder_menu() -> Result<()> {
    static READY: Mutex<Option<Instant>> = Mutex::new(None);
    let mut ready = READY.lock().unwrap_or_else(PoisonError::into_inner);
    if ready.is_some_and(|at| at.elapsed() < FRESH) {
        return Ok(());
    }
    match find(FINDER)? {
        Some("use") => jobs::background(revive),
        Some("default") => elect(FINDER, "use")?,
        Some(_) => bail!(
            "The Nitfix Finder extension is off. Turn it on in System Settings > General > Login Items & Extensions."
        ),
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
    std::thread::sleep(START_TIME);
    if process::run("/usr/bin/pgrep", &["-x", "NitfixFinder"], TIMEOUT).is_ok() {
        return;
    }
    if let Err(error) = elect(FINDER, "ignore").and_then(|()| elect(FINDER, "use")) {
        log::error(format_args!("the Finder extension did not start: {error:#}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nitfix_platform::sharing;

    #[test]
    fn listings_show_the_user_choice() {
        let listing = "+    com.apple.share.Mail.compose-back-to-sender(871)\n-    com.apple.share.Mail.compose(871)\n     com.example.other(1.0)\n";
        assert_eq!(parse_election(listing, sharing::MAIL), Some("ignore"));
        assert_eq!(parse_election(listing, "com.example.other"), Some("default"));
        assert_eq!(parse_election(listing, sharing::AIRDROP), None);
    }
}
