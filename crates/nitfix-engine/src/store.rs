//! `settings.json`, saved atomically. Anything unreadable is copied aside before it is replaced.

use anyhow::{Context, Result};
use nitfix_core::{
    FeatureId,
    settings::{Entry, Settings},
};
use nitfix_platform::log;
use serde::Deserialize;
use serde_json::{Map, Value};
use std::{
    fs::{self, File},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub(crate) struct Store {
    path: PathBuf,
    settings: Settings,
    /// Something was chosen in 0.2 or later. Version 0.1 never wrote this.
    chosen: bool,
    /// Entries of features this version does not know, kept for the version that does.
    unknown: Map<String, Value>,
}

impl Store {
    pub fn load(path: PathBuf) -> Result<Self> {
        let mut store = Self { path, settings: Settings::default(), chosen: false, unknown: Map::new() };
        let bytes = match fs::read(&store.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(store),
            Err(error) => return Err(error).context("Settings could not be read"),
        };
        if !store.parse(&bytes) {
            store.set_aside(&bytes).context("Damaged settings could not be set aside")?;
        }
        Ok(store)
    }

    /// Keeps one copy of each damaged file, however often it is loaded.
    fn set_aside(&self, bytes: &[u8]) -> Result<()> {
        let folder = self.path.parent().context("The settings have no folder")?;
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let name = entry.file_name();
            let is_copy =
                name.to_str().is_some_and(|name| name.starts_with("settings.damaged-") && name.ends_with(".json"));
            // A copy that cannot be read does not count.
            if is_copy && fs::read(entry.path()).is_ok_and(|kept| kept == bytes) {
                return Ok(());
            }
        }
        let mut seconds = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        let (aside, mut file) = loop {
            let aside = folder.join(format!("settings.damaged-{seconds}.json"));
            match File::create_new(&aside) {
                Ok(file) => break (aside, file),
                // Never replaces a copy of other damage from the same second.
                Err(error) if error.kind() == ErrorKind::AlreadyExists => seconds += 1,
                Err(error) => return Err(error.into()),
            }
        };
        if let Err(error) = file.write_all(bytes) {
            // Half a copy would match nothing, and every launch would leave another.
            let _ = fs::remove_file(&aside);
            return Err(error.into());
        }
        log::error(format_args!("damaged settings kept at {}", aside.display()));
        Ok(())
    }

    /// Reads every entry it can. Returns false when something had to be left out.
    fn parse(&mut self, bytes: &[u8]) -> bool {
        let Ok(Value::Object(mut root)) = serde_json::from_slice(bytes) else { return false };
        self.chosen = root.get("chosen") == Some(&Value::Bool(true));
        let entries = match root.remove("features") {
            None => return true,
            Some(Value::Object(entries)) => entries,
            Some(_) => return false,
        };
        let mut complete = true;
        for (slug, value) in entries {
            match (FeatureId::from_slug(&slug), Entry::deserialize(&value).ok()) {
                (None, _) => {
                    self.unknown.insert(slug, value);
                }
                (Some(id), Some(entry)) => {
                    self.settings.features.insert(id, entry);
                }
                (Some(_), None) => complete = false,
            }
        }
        complete
    }

    pub fn entry(&self, id: FeatureId) -> Option<&Entry> {
        self.settings.features.get(&id)
    }

    /// Nobody chose anything yet. Someone who turned everything off in 0.1 before the update counts as new.
    pub fn is_new(&self) -> bool {
        !self.chosen && !self.settings.features.values().any(|entry| entry.enabled)
    }

    /// Turns features on with a single write.
    pub fn enable_all(&mut self, ids: &[FeatureId]) -> Result<()> {
        let old = self.settings.features.clone();
        for id in ids {
            self.settings.features.entry(*id).or_default().enabled = true;
        }
        let saved = self.save();
        if saved.is_err() {
            self.settings.features = old;
        }
        saved
    }

    /// Changes one entry and saves. The change is undone when saving fails.
    pub fn update(&mut self, id: FeatureId, change: impl FnOnce(&mut Entry)) -> Result<()> {
        let old = self.settings.features.get(&id).cloned();
        let mut new = old.clone().unwrap_or_default();
        change(&mut new);
        if old.as_ref() == Some(&new) {
            return Ok(());
        }
        self.settings.features.insert(id, new);
        let saved = self.save();
        if saved.is_err() {
            match old {
                Some(old) => self.settings.features.insert(id, old),
                None => self.settings.features.remove(&id),
            };
        }
        saved
    }

    fn save(&self) -> Result<()> {
        let mut root = serde_json::to_value(&self.settings)?;
        root["chosen"] = true.into();
        if let Some(Value::Object(features)) = root.get_mut("features") {
            features.extend(self.unknown.clone());
        }
        write_atomic(&self.path, &serde_json::to_vec_pretty(&root)?).context("Settings could not be saved")
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let temporary = path.with_extension("json.new");
    let mut file = File::create(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(fs::rename(&temporary, path)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::TempDir;
    use nitfix_core::CATALOG;
    use serde_json::json;

    #[test]
    fn settings_survive_a_reload_with_entries_of_other_versions() -> Result<()> {
        let dir = TempDir::new()?;
        let path = dir.path().join("settings.json");
        let id = CATALOG[0].id;
        fs::write(&path, json!({"features": {"from-the-future": {"enabled": true, "extra": 1}}}).to_string())?;
        let mut store = Store::load(path.clone())?;
        store.update(id, |entry| {
            entry.enabled = true;
            entry.options = json!({"size": 3});
        })?;
        store.update(id, |entry| entry.enabled = true)?;
        let store = Store::load(path.clone())?;
        assert_eq!(store.entry(id), Some(&Entry { enabled: true, hotkey: None, options: json!({"size": 3}) }));
        let raw: Value = serde_json::from_slice(&fs::read(&path)?)?;
        assert_eq!(raw["features"]["from-the-future"], json!({"enabled": true, "extra": 1}));
        assert_eq!(fs::read_dir(dir.path())?.count(), 1);
        Ok(())
    }

    /// In order of their names.
    fn damaged_copies(dir: &TempDir) -> Result<Vec<Vec<u8>>> {
        let mut paths = Vec::new();
        for entry in fs::read_dir(dir.path())? {
            let entry = entry?;
            if entry.file_name().to_string_lossy().starts_with("settings.damaged-") {
                paths.push(entry.path());
            }
        }
        paths.sort();
        Ok(paths.into_iter().map(fs::read).collect::<Result<_, _>>()?)
    }

    #[test]
    fn a_truncated_file_is_kept_aside() -> Result<()> {
        let dir = TempDir::new()?;
        let path = dir.path().join("settings.json");
        fs::write(&path, b"{\"features\": {\"x")?;
        let mut store = Store::load(path.clone())?;
        store.update(CATALOG[0].id, |entry| entry.enabled = true)?;
        assert_eq!(damaged_copies(&dir)?, [b"{\"features\": {\"x"]);
        assert!(Store::load(path)?.entry(CATALOG[0].id).is_some_and(|entry| entry.enabled));
        Ok(())
    }

    #[test]
    fn each_damage_is_kept_once() -> Result<()> {
        let dir = TempDir::new()?;
        let path = dir.path().join("settings.json");
        for damage in [b"{one", b"{two"] {
            fs::write(&path, damage)?;
            Store::load(path.clone())?;
            Store::load(path.clone())?;
            assert_eq!(fs::read(&path)?, damage, "loading changed the original");
        }
        assert_eq!(damaged_copies(&dir)?, [b"{one", b"{two"]);
        Ok(())
    }

    #[test]
    fn a_session_saved_by_an_older_version_is_harmless() -> Result<()> {
        let dir = TempDir::new()?;
        let path = dir.path().join("settings.json");
        let id = FeatureId::KeepAwake;
        let options = json!({"session": {"pid": 1}, "kept": 1});
        fs::write(&path, json!({"features": {id.slug(): {"enabled": true, "options": options}}}).to_string())?;
        let store = Store::load(path)?;
        assert_eq!(store.entry(id), Some(&Entry { enabled: true, hotkey: None, options }));
        assert!(damaged_copies(&dir)?.is_empty());
        Ok(())
    }

    #[test]
    fn one_bad_entry_does_not_lose_the_others() -> Result<()> {
        let dir = TempDir::new()?;
        let path = dir.path().join("settings.json");
        let (good, bad) = (&CATALOG[0], &CATALOG[1]);
        let mut features = Map::new();
        features.insert(good.slug.into(), json!({"enabled": true}));
        features.insert(bad.slug.into(), json!({"enabled": "yes"}));
        fs::write(&path, json!({ "features": features }).to_string())?;
        let store = Store::load(path)?;
        assert!(store.entry(good.id).is_some_and(|entry| entry.enabled));
        assert_eq!(store.entry(bad.id), None);
        assert_eq!(damaged_copies(&dir)?.len(), 1);
        Ok(())
    }
}
