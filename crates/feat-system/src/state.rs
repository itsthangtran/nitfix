//! Small JSON files that remember what to restore, even after a crash.

use anyhow::{Context, Result};
use nitfix_platform::paths;
use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

pub struct File {
    path: PathBuf,
}

impl File {
    pub fn new(name: &str) -> Self {
        Self::at(&paths::support_dir().join("state"), name)
    }

    pub fn at(folder: &Path, name: &str) -> Self {
        Self { path: folder.join(format!("{name}.json")) }
    }

    pub fn load<T: DeserializeOwned + Default>(&self) -> Result<T> {
        match fs::read(&self.path) {
            Ok(bytes) => serde_json::from_slice(&bytes).with_context(|| format!("Reading {}", self.path.display())),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(T::default()),
            Err(error) => Err(error).with_context(|| format!("Reading {}", self.path.display())),
        }
    }

    /// Replaces the file in one step.
    pub fn save(&self, value: &impl Serialize) -> Result<()> {
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder)?;
        }
        let draft = self.path.with_extension("tmp");
        fs::write(&draft, serde_json::to_vec(value)?)?;
        fs::rename(&draft, &self.path).with_context(|| format!("Saving {}", self.path.display()))
    }
}
