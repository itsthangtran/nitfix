//! Features that hold one Finder preference at a value while they are on.

use crate::{
    behavior::Part,
    ctx::{Ctx, FINDER},
};
use anyhow::{Context, Result};
use nitfix_core::{FeatureId, Host};
use nitfix_platform::{
    defaults::{self, Domain},
    paths,
};
use serde_json::{Value, json};
use std::{fs, io::ErrorKind, path::PathBuf, sync::Arc};

pub const COLUMN_SIZING: &str = "_FXEnableColumnAutoSizing";

/// Changes a preference and can put it back, also after a crash: the earlier value is on disk
/// before the preference changes.
struct Held {
    domain: Domain,
    key: &'static str,
    value: Value,
    file: PathBuf,
}

impl Held {
    /// Returns whether the preference changed.
    fn apply(&self) -> Result<bool> {
        let now = self.domain.read(self.key)?;
        if now.as_ref() == Some(&self.value) {
            return Ok(false);
        }
        if !self.file.exists() {
            let folder = self.file.parent().context("The restore file has no folder")?;
            fs::create_dir_all(folder)?;
            let draft = self.file.with_extension("draft");
            fs::write(&draft, json!({ "before": now }).to_string())?;
            fs::rename(&draft, &self.file)?;
        }
        self.domain.write(self.key, Some(&self.value))
    }

    fn restore(&self) -> Result<bool> {
        let saved = match fs::read(&self.file) {
            Ok(saved) => saved,
            Err(missing) if missing.kind() == ErrorKind::NotFound => return Ok(false),
            Err(problem) => return Err(problem.into()),
        };
        // A damaged file cannot say what was there, so fall back to the system default.
        let before = serde_json::from_slice::<Value>(&saved).ok().and_then(|saved| saved.get("before").cloned());
        let before = before.filter(|value| !value.is_null());
        // Leave a value that someone changed in the meantime.
        let ours = self.domain.read(self.key)?.as_ref() == Some(&self.value);
        let changed = ours && self.domain.write(self.key, before.as_ref())?;
        fs::remove_file(&self.file)?;
        Ok(changed)
    }
}

pub struct Preference {
    id: FeatureId,
    held: Held,
}

impl Preference {
    fn new(id: FeatureId, key: &'static str) -> Self {
        let file = paths::support_dir().join("restore").join(format!("{}.json", id.slug()));
        Self { id, held: Held { domain: Domain::app(FINDER), key, value: json!(true), file } }
    }

    pub fn hidden_files() -> Self {
        Self::new(FeatureId::ShowHiddenFiles, "AppleShowAllFiles")
    }

    /// Finder measures the names itself. Accessibility can read column widths but not set them.
    pub fn column_width() -> Self {
        Self::new(FeatureId::AutoColumnWidth, COLUMN_SIZING)
    }
}

impl Part for Preference {
    fn id(&self) -> FeatureId {
        self.id
    }

    fn follows_focus(&self) -> bool {
        false
    }

    fn start(&mut self, _ctx: &Arc<Ctx>, _host: &dyn Host) -> Result<()> {
        if self.held.apply()? {
            defaults::restart("Finder");
        }
        Ok(())
    }

    fn stop(&mut self, _ctx: &Arc<Ctx>, _host: &dyn Host) -> Result<()> {
        if self.held.restore()? {
            defaults::restart("Finder");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::create::tests::Scratch;

    fn held(dir: &Scratch) -> Held {
        Held {
            domain: Domain::app(dir.0.join("sample").to_string_lossy()),
            key: "flag",
            value: json!(true),
            file: dir.0.join("restore/sample.json"),
        }
    }

    #[test]
    fn the_first_value_survives_a_crash_between_two_starts() {
        for before in [None, Some(json!(false))] {
            let dir = Scratch::new();
            let held = held(&dir);
            held.domain.write("flag", before.as_ref()).unwrap();
            assert!(held.apply().unwrap());
            assert!(!held.apply().unwrap());
            // A crash after saving but before writing.
            held.domain.write("flag", before.as_ref()).unwrap();
            assert!(held.apply().unwrap());
            assert!(held.restore().unwrap());
            assert_eq!(held.domain.read("flag").unwrap(), before);
            assert!(!held.restore().unwrap());
        }
    }

    #[test]
    fn values_that_belong_to_the_user_stay() {
        let dir = Scratch::new();
        let held = held(&dir);
        held.domain.write("flag", Some(&json!(true))).unwrap();
        assert!(!held.apply().unwrap());
        assert!(!held.restore().unwrap());
        assert_eq!(held.domain.read("flag").unwrap(), Some(json!(true)));
        held.domain.write("flag", None).unwrap();
        held.apply().unwrap();
        held.domain.write("flag", Some(&json!(false))).unwrap();
        assert!(!held.restore().unwrap());
        assert_eq!(held.domain.read("flag").unwrap(), Some(json!(false)));
    }

    #[test]
    fn a_damaged_restore_file_still_clears_our_value() {
        let dir = Scratch::new();
        let held = held(&dir);
        held.apply().unwrap();
        fs::write(&held.file, "{").unwrap();
        assert!(held.restore().unwrap());
        assert_eq!(held.domain.read("flag").unwrap(), None);
    }
}
