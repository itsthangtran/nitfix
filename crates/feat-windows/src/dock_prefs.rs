//! Dock settings: the auto-hide delay, the blocked screen edge, and spacers.

use crate::common::{Options, choice, number};
use anyhow::{Context, Result, bail};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output, settings::OptionSpec};
use nitfix_platform::{
    defaults::{self, Domain},
    dock::{self, Section},
    paths,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

const AUTOHIDE: &str = "autohide";
const DELAY: &str = "autohide-delay";
/// Seconds. Longer than anyone holds the pointer at the edge.
const NEVER: f64 = 1000.0;

/// What the person had before.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Before {
    /// `None` when the setting was unset.
    value: Option<Value>,
}

/// Two features change the same settings, so one record keeps what each wants and what to put
/// back. It is saved before the first change and survives a crash.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Ledger {
    #[serde(default)]
    block: bool,
    #[serde(default)]
    delay: Option<f64>,
    #[serde(default)]
    autohide_before: Option<Before>,
    #[serde(default)]
    delay_before: Option<Before>,
}

/// A setting to write.
type Change = (&'static str, Option<Value>);

impl Ledger {
    /// Remembers the present values of settings that are about to change.
    fn remember(&mut self, read: impl Fn(&str) -> Result<Option<Value>>) -> Result<()> {
        if self.block && self.autohide_before.is_none() {
            self.autohide_before = Some(Before { value: read(AUTOHIDE)? });
        }
        if (self.block || self.delay.is_some()) && self.delay_before.is_none() {
            self.delay_before = Some(Before { value: read(DELAY)? });
        }
        Ok(())
    }

    /// The settings to write, and the record to keep after they are written.
    fn settle(&self) -> (Vec<Change>, Self) {
        let (mut changes, mut after) = (Vec::new(), self.clone());
        if self.block {
            changes.push((AUTOHIDE, Some(json!(true))));
        } else if let Some(Before { value }) = after.autohide_before.take() {
            changes.push((AUTOHIDE, value));
        }
        if self.block {
            changes.push((DELAY, Some(json!(NEVER))));
        } else if let Some(delay) = self.delay {
            changes.push((DELAY, Some(json!(delay))));
        } else if let Some(Before { value }) = after.delay_before.take() {
            changes.push((DELAY, value));
        }
        (changes, after)
    }
}

/// Changes what one feature wants and brings the settings in line. Returns whether any changed.
fn update(file: &Path, domain: &Domain, change: impl FnOnce(&mut Ledger)) -> Result<bool> {
    static LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCK.lock();
    let mut ledger: Ledger = match fs::read(file) {
        Ok(bytes) => serde_json::from_slice(&bytes).with_context(|| format!("{} is damaged", file.display()))?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ledger::default(),
        Err(error) => return Err(error).with_context(|| format!("{} cannot be read", file.display())),
    };
    change(&mut ledger);
    ledger.remember(|key| domain.read(key))?;
    save(file, &ledger)?;
    let (changes, after) = ledger.settle();
    let mut changed = false;
    for (key, value) in changes {
        changed |= domain.write(key, value.as_ref())?;
    }
    save(file, &after)?;
    Ok(changed)
}

fn save(file: &Path, ledger: &Ledger) -> Result<()> {
    if *ledger == Ledger::default() {
        return match fs::remove_file(file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        };
    }
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let draft = file.with_extension("tmp");
    fs::write(&draft, serde_json::to_vec_pretty(ledger)?)?;
    Ok(fs::rename(draft, file)?)
}

fn apply(change: impl FnOnce(&mut Ledger)) -> Result<()> {
    let file: PathBuf = paths::support_dir().join("dock-settings.json");
    if update(&file, &Domain::app("com.apple.dock"), change)? {
        defaults::restart("Dock");
    }
    Ok(())
}

pub struct EdgeBlock;

impl Feature for EdgeBlock {
    fn id(&self) -> FeatureId {
        FeatureId::DockBlockEdgeReveal
    }

    fn enable(&mut self, _host: &dyn Host) -> Result<()> {
        apply(|ledger| ledger.block = true)
    }

    fn disable(&mut self, _host: &dyn Host) -> Result<()> {
        apply(|ledger| ledger.block = false)
    }
}

pub struct NoDelay;

impl Feature for NoDelay {
    fn id(&self) -> FeatureId {
        FeatureId::DockNoDelay
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        let delay = Options::load(host, self.id()).number("delay", 0.0).clamp(0.0, 5.0);
        apply(|ledger| ledger.delay = Some(delay))
    }

    fn disable(&mut self, _host: &dyn Host) -> Result<()> {
        apply(|ledger| ledger.delay = None)
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![number("delay", "Delay before the Dock shows", 0.0, (0.0, 2.0, 0.1), "s")]
    }
}

pub struct Spacers;

impl Feature for Spacers {
    fn id(&self) -> FeatureId {
        FeatureId::DockSpacers
    }

    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        let options = Options::load(host, self.id());
        let pick = |key: &str, default: &str| {
            invocation.args.get(key).and_then(Value::as_str).unwrap_or(options.text(key, default)).to_owned()
        };
        let section = match pick("section", "apps").as_str() {
            "apps" => Section::Apps,
            "trash" => Section::Files,
            other => bail!("{other} is not apps or trash"),
        };
        let small = match pick("size", "regular").as_str() {
            "regular" => false,
            "small" => true,
            other => bail!("{other} is not regular or small"),
        };
        dock::add_spacer(section, small)?;
        Ok(Output::default())
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![
            choice("section", "Section", "apps", &[("apps", "Apps"), ("trash", "Next to the Trash")]),
            choice("size", "Size", "regular", &[("regular", "Regular"), ("small", "Small")]),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Sandbox {
        dir: PathBuf,
        domain: Domain,
    }

    impl Sandbox {
        fn new(name: &str) -> Result<Self> {
            let dir =
                std::env::temp_dir().canonicalize()?.join(format!("nitfix-dock-prefs-{name}-{}", std::process::id()));
            fs::create_dir_all(&dir)?;
            Ok(Self { domain: Domain::app(dir.join("dock").to_string_lossy()), dir })
        }

        fn update(&self, change: impl FnOnce(&mut Ledger)) -> Result<bool> {
            update(&self.dir.join("ledger.json"), &self.domain, change)
        }

        fn values(&self) -> Result<(Option<Value>, Option<Value>)> {
            Ok((self.domain.read(AUTOHIDE)?, self.domain.read(DELAY)?))
        }
    }

    impl Drop for Sandbox {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn both_features_share_the_settings_and_the_last_one_restores_them() -> Result<()> {
        let dock = Sandbox::new("share")?;
        dock.domain.write(AUTOHIDE, Some(&json!(false)))?;
        assert!(dock.update(|ledger| ledger.delay = Some(0.0))?);
        assert!(dock.update(|ledger| ledger.block = true)?);
        assert_eq!(dock.values()?, (Some(json!(true)), Some(json!(NEVER))));
        assert!(!dock.update(|ledger| ledger.block = true)?);
        dock.update(|ledger| ledger.block = false)?;
        assert_eq!(dock.values()?.0, Some(json!(false)));
        assert_eq!(dock.values()?.1.and_then(|delay| delay.as_f64()), Some(0.0));
        dock.update(|ledger| ledger.delay = None)?;
        assert_eq!(dock.values()?, (Some(json!(false)), None));
        assert!(!dock.dir.join("ledger.json").exists());
        Ok(())
    }

    #[test]
    fn a_crash_between_saving_and_writing_keeps_the_original_values() -> Result<()> {
        let dock = Sandbox::new("crash")?;
        dock.domain.write(DELAY, Some(&json!(0.5)))?;
        dock.update(|ledger| ledger.block = true)?;
        // A new launch enables again and must not take the changed values for the original ones.
        dock.update(|ledger| ledger.block = true)?;
        dock.update(|ledger| ledger.block = false)?;
        assert_eq!(dock.values()?, (None, Some(json!(0.5))));
        Ok(())
    }

    #[test]
    fn disabling_without_enabling_changes_nothing() -> Result<()> {
        let dock = Sandbox::new("idle")?;
        assert!(!dock.update(|ledger| ledger.block = false)?);
        assert_eq!(dock.values()?, (None, None));
        Ok(())
    }
}
