//! Reads and writes any app's preferences.
//!
//! A feature reads the old value before writing, and writes it back in `disable`.

use crate::{cf, log, paths, process};
use anyhow::{Context, Result, bail};
use objc2_core_foundation::{
    CFPreferencesCopyValue, CFPreferencesSetValue, CFPreferencesSynchronize, CFString, kCFPreferencesAnyApplication,
    kCFPreferencesAnyHost, kCFPreferencesCurrentHost, kCFPreferencesCurrentUser,
};
use objc2_foundation::{NSDistributedNotificationCenter, NSString};
use serde_json::Value;
use std::{collections::BTreeSet, sync::Mutex, time::Duration};

const RESTART_DELAY: Duration = Duration::from_millis(400);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Domain {
    /// `None` is the global domain.
    app: Option<String>,
    by_host: bool,
}

impl Domain {
    /// For example `com.apple.dock`.
    pub fn app(id: impl Into<String>) -> Self {
        Self { app: Some(id.into()), by_host: false }
    }

    /// What `defaults` calls `-g`.
    pub fn global() -> Self {
        Self { app: None, by_host: false }
    }

    /// Preferences a sandboxed app keeps in its container. Needs Full Disk Access.
    pub fn container(bundle: &str) -> Self {
        let file = format!("Library/Containers/{bundle}/Data/Library/Preferences/{bundle}");
        Self::app(paths::home().join(file).to_string_lossy())
    }

    /// The per-machine variant, `defaults -currentHost`.
    pub fn by_host(self) -> Self {
        Self { by_host: true, ..self }
    }

    fn with<R>(&self, work: impl FnOnce(&CFString, &CFString, &CFString) -> R) -> R {
        let name = self.app.as_deref().map(CFString::from_str);
        unsafe {
            let host = if self.by_host { kCFPreferencesCurrentHost } else { kCFPreferencesAnyHost };
            work(name.as_deref().unwrap_or(kCFPreferencesAnyApplication), kCFPreferencesCurrentUser, host)
        }
    }

    /// `None` when the key is unset, which is different from any default the app has.
    pub fn read(&self, key: &str) -> Result<Option<Value>> {
        self.with(|app, user, host| {
            CFPreferencesSynchronize(app, user, host);
            CFPreferencesCopyValue(&CFString::from_str(key), app, user, host)
        })
        .map(|value| cf::to_json(&value))
        .transpose()
        .with_context(|| format!("Reading the {key} preference"))
    }

    /// Writes and saves; `None` removes the key. Returns whether anything changed, so callers
    /// restart the owning app only when needed.
    pub fn write(&self, key: &str, value: Option<&Value>) -> Result<bool> {
        if self.read(key).is_ok_and(|current| current.as_ref() == value) {
            return Ok(false);
        }
        let value = value.map(cf::from_json).transpose()?;
        let saved = self.with(|app, user, host| {
            unsafe { CFPreferencesSetValue(&CFString::from_str(key), value.as_deref(), app, user, host) };
            CFPreferencesSynchronize(app, user, host)
        });
        if !saved {
            bail!("The {key} preference could not be saved");
        }
        Ok(true)
    }
}

/// Posts a distributed notification that some system processes reload on.
pub fn notify(name: &str) {
    unsafe {
        NSDistributedNotificationCenter::defaultCenter().postNotificationName_object_userInfo_deliverImmediately(
            &NSString::from_str(name),
            None,
            None,
            true,
        );
    }
}

static PENDING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// Quits a process that the system starts again, such as `Dock` or `SystemUIServer`, so it reads
/// new preferences. Calls close together become one restart.
pub fn restart(process: &str) {
    let Ok(mut pending) = PENDING.lock() else { return };
    let first = pending.is_empty();
    pending.insert(process.to_owned());
    drop(pending);
    if first
        && std::thread::Builder::new()
            .name("nitfix-restart".into())
            .spawn(|| {
                std::thread::sleep(RESTART_DELAY);
                flush_restarts();
            })
            .is_err()
    {
        flush_restarts();
    }
}

/// Performs waiting restarts now. The engine calls this before the app quits.
pub fn flush_restarts() {
    let names = PENDING.lock().map(|mut pending| std::mem::take(&mut *pending)).unwrap_or_default();
    for name in names {
        if let Err(error) = process::kill_all(&name) {
            log::error(format_args!("restarting {name} failed: {error}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn values_round_trip_and_unchanged_writes_are_reported() -> Result<()> {
        let dir = std::env::temp_dir().canonicalize()?.join(format!("nitfix-defaults-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let domain = Domain::app(dir.join("sample").to_string_lossy());
        assert_eq!(domain.read("size")?, None);
        assert!(domain.write("size", Some(&json!(48)))?);
        assert!(!domain.write("size", Some(&json!(48)))?);
        assert_eq!(domain.read("size")?, Some(json!(48)));
        assert!(domain.write("size", None)?);
        assert_eq!(domain.read("size")?, None);
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
