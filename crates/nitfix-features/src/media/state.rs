//! Small files that outlive a crash: what a setting was before a feature changed it.

use anyhow::{Context, Result};
use nitfix_platform::{defaults::Domain, paths};
use serde_json::{Value, json};
use std::{fs, io::ErrorKind, path::PathBuf};

#[derive(Clone, Debug)]
pub struct StateFile(PathBuf);

impl StateFile {
    pub fn new(name: &str) -> Self {
        Self(paths::support_dir().join("state").join(format!("{name}.json")))
    }

    #[cfg(test)]
    pub fn at(path: PathBuf) -> Self {
        Self(path)
    }

    /// `None` when there is no file, or it is damaged.
    pub fn read(&self) -> Option<Value> {
        serde_json::from_slice(&fs::read(&self.0).ok()?).ok()
    }

    pub fn write(&self, value: &Value) -> Result<()> {
        let folder = self.0.parent().context("The state file has no folder")?;
        fs::create_dir_all(folder)?;
        let draft = self.0.with_extension("draft");
        fs::write(&draft, serde_json::to_vec(value)?)?;
        fs::rename(&draft, &self.0).context("The previous setting could not be saved")
    }

    pub fn clear(&self) -> Result<()> {
        match fs::remove_file(&self.0) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }
}

/// One preference a feature changes and later puts back.
pub struct Setting {
    pub domain: Domain,
    pub key: &'static str,
    pub saved: StateFile,
}

impl Setting {
    /// Saves the user's value first, once, then writes `value`.
    pub fn change(&self, value: &Value) -> Result<bool> {
        if self.saved.read().is_none() {
            let before = self.domain.read(self.key)?;
            self.saved.write(&json!({ "before": before }))?;
        }
        self.domain.write(self.key, Some(value))
    }

    /// Puts the user's value back. Does nothing when nothing was changed.
    pub fn restore(&self) -> Result<bool> {
        let Some(saved) = self.saved.read() else { return Ok(false) };
        let before = saved.get("before").filter(|value| !value.is_null());
        let changed = self.domain.write(self.key, before)?;
        self.saved.clear()?;
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setting_returns_to_the_users_value_even_after_a_crash() -> Result<()> {
        let dir = std::env::temp_dir().canonicalize()?.join(format!("nitfix-setting-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let setting = || Setting {
            domain: Domain::app(dir.join("sample").to_string_lossy()),
            key: "pointer",
            saved: StateFile::at(dir.join("state/pointer.json")),
        };
        for before in [None, Some(json!(false)), Some(json!(3))] {
            setting().domain.write("pointer", before.as_ref())?;
            setting().change(&json!(true))?;
            // The app starts again after a crash and finds its own value.
            setting().change(&json!(true))?;
            assert_eq!(setting().domain.read("pointer")?, Some(json!(true)));
            setting().restore()?;
            assert_eq!(setting().domain.read("pointer")?, before);
            setting().domain.write("pointer", Some(&json!(7)))?;
            assert!(!setting().restore()?);
            assert_eq!(setting().domain.read("pointer")?, Some(json!(7)));
        }
        fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
