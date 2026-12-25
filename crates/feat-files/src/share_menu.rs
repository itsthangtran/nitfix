//! Removes AirDrop, Mail and Messages from the system Share menu by turning off their
//! extensions, and puts back whatever the user had chosen before.

use crate::{
    downloads::state_reply,
    jobs,
    tool::{flag, said, switch},
};
use anyhow::{Context, Result, bail};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output, settings::OptionSpec};
use nitfix_platform::{log, paths, process, sharing};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::Duration,
};

const TOOL: &str = "/usr/bin/pluginkit";
const TIMEOUT: Duration = Duration::from_secs(10);
const SERVICES: [(&str, &str, &str); 3] = [
    ("airdrop", "Remove AirDrop", sharing::AIRDROP),
    ("mail", "Remove Mail", sharing::MAIL),
    ("messages", "Remove Messages", sharing::MESSAGES),
];

/// `use`, `ignore` or `default`, the words `pluginkit` takes.
type Election = String;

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

fn election(id: &str) -> Result<&'static str> {
    let listing = process::run(TOOL, &["-m", "-i", id], TIMEOUT)?;
    parse_election(&listing, id).with_context(|| format!("{id} is not part of this macOS version"))
}

fn elect(id: &str, election: &str) -> Result<()> {
    process::run(TOOL, &["-e", election, "-i", id], TIMEOUT).map(|_| ())
}

/// Whether this extension is turned off, by us or in System Settings.
pub fn is_excluded(id: &str) -> Result<bool> {
    Ok(election(id)? == "ignore")
}

/// The saved elections and the work on them. One change at a time.
static CHANGING: Mutex<()> = Mutex::new(());

trait Elections {
    fn get(&self, id: &str) -> Result<Election>;
    fn set(&self, id: &str, election: &str) -> Result<()>;
}

struct System;

impl Elections for System {
    fn get(&self, id: &str) -> Result<Election> {
        election(id).map(str::to_owned)
    }

    fn set(&self, id: &str, election: &str) -> Result<()> {
        elect(id, election)
    }
}

fn state_file() -> PathBuf {
    paths::support_dir().join("share-menu.json")
}

fn load(file: &Path) -> BTreeMap<String, Election> {
    fs::read(file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

fn save(file: &Path, before: &BTreeMap<String, Election>) -> Result<()> {
    if before.is_empty() {
        return match fs::remove_file(file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        };
    }
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let partial = file.with_extension("partial");
    fs::write(&partial, serde_json::to_vec(before)?)?;
    Ok(fs::rename(partial, file)?)
}

/// Turns off the wanted extensions and gives the others back their old state. The old state is
/// on disk before anything changes, so a crash in between can still be undone.
fn apply(file: &Path, wanted: &[&str], system: &dyn Elections) -> Result<()> {
    let mut before = load(file);
    let mut failed = Vec::new();
    for (_, _, id) in SERVICES {
        let result = if wanted.contains(&id) {
            system.get(id).and_then(|now| {
                if now == "ignore" {
                    return Ok(());
                }
                before.insert(id.to_owned(), now);
                save(file, &before)?;
                system.set(id, "ignore")
            })
        } else if let Some(old) = before.get(id) {
            system.set(id, old).and_then(|()| {
                before.remove(id);
                save(file, &before)
            })
        } else {
            Ok(())
        };
        failed.extend(result.err().map(|error| format!("{error:#}")));
    }
    if failed.is_empty() { Ok(()) } else { bail!("The Share menu could not be changed: {}", failed.join("; ")) }
}

fn change(wanted: &[&str]) -> Result<()> {
    let _guard = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
    apply(&state_file(), wanted, &System)
}

pub struct ShareMenu;

impl Feature for ShareMenu {
    fn id(&self) -> FeatureId {
        FeatureId::ShareMenuExclude
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        let options = host.options(self.id());
        let wanted: Vec<_> =
            SERVICES.iter().filter(|(key, ..)| flag(&options, key, false)).map(|(_, _, id)| *id).collect();
        jobs::background(move || {
            if let Err(error) = change(&wanted) {
                log::error(format_args!("{error:#}"));
            }
        });
        Ok(())
    }

    /// Waits for the change, because the app may be about to quit.
    fn disable(&mut self, _host: &dyn Host) -> Result<()> {
        change(&[])
    }

    fn run(&mut self, invocation: &Invocation, _host: &dyn Host) -> Result<Output> {
        state_reply(invocation).unwrap_or_else(|| Ok(said("on")))
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        SERVICES.iter().map(|(key, label, _)| switch(key, label, false)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::Scratch;
    use std::cell::RefCell;

    struct Fake {
        now: RefCell<BTreeMap<String, Election>>,
        broken: bool,
    }

    impl Elections for Fake {
        fn get(&self, id: &str) -> Result<Election> {
            Ok(self.now.borrow()[id].clone())
        }

        fn set(&self, id: &str, election: &str) -> Result<()> {
            if self.broken {
                bail!("broken");
            }
            self.now.borrow_mut().insert(id.to_owned(), election.to_owned());
            Ok(())
        }
    }

    fn fake(airdrop: &str, mail: &str, messages: &str) -> Fake {
        let now = [(sharing::AIRDROP, airdrop), (sharing::MAIL, mail), (sharing::MESSAGES, messages)];
        Fake { now: RefCell::new(now.map(|(id, election)| (id.to_owned(), election.to_owned())).into()), broken: false }
    }

    #[test]
    fn each_extension_gets_its_own_old_state_back() -> Result<()> {
        let file = Scratch::new();
        let file = file.0.join("state.json");
        let system = fake("use", "default", "ignore");
        apply(&file, &[sharing::AIRDROP, sharing::MAIL, sharing::MESSAGES], &system)?;
        assert!(system.now.borrow().values().all(|election| election == "ignore"));
        // Running again must not save our own change as the old state.
        apply(&file, &[sharing::MAIL], &system)?;
        assert_eq!(*system.now.borrow(), *fake("use", "ignore", "ignore").now.borrow());
        apply(&file, &[], &system)?;
        assert_eq!(*system.now.borrow(), *fake("use", "default", "ignore").now.borrow());
        assert!(!file.exists());
        Ok(())
    }

    #[test]
    fn a_failed_restore_is_remembered_for_the_next_try() -> Result<()> {
        let scratch = Scratch::new();
        let file = scratch.0.join("state.json");
        let mut system = fake("use", "use", "use");
        apply(&file, &[sharing::MAIL], &system)?;
        system.broken = true;
        assert!(apply(&file, &[], &system).is_err());
        system.broken = false;
        apply(&file, &[], &system)?;
        assert_eq!(system.now.borrow()[sharing::MAIL], "use");
        Ok(())
    }

    #[test]
    fn listings_show_the_user_choice() {
        let listing = "+    com.apple.share.Mail.compose-back-to-sender(871)\n-    com.apple.share.Mail.compose(871)\n     com.example.other(1.0)\n";
        assert_eq!(parse_election(listing, sharing::MAIL), Some("ignore"));
        assert_eq!(parse_election(listing, "com.example.other"), Some("default"));
        assert_eq!(parse_election(listing, sharing::AIRDROP), None);
    }
}
