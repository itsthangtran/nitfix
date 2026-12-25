//! Makes a folder with an invisible name to drag between sidebar favorites.

use anyhow::{Context, Result};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output};
use nitfix_platform::{finder, paths};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

/// A no-break space draws nothing, and Finder does not trim it like a normal space.
const BLANK: &str = "\u{a0}";

/// Each spacer has one blank more than the last, because the sidebar needs separate folders.
fn add_spacer(folder: &Path) -> Result<PathBuf> {
    fs::create_dir_all(folder).context("The spacer folder could not be created")?;
    for count in 1..=200 {
        let path = folder.join(BLANK.repeat(count));
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(taken) if taken.kind() == ErrorKind::AlreadyExists => {}
            Err(problem) => return Err(problem).context("The spacer could not be created"),
        }
    }
    anyhow::bail!("There are too many spacers")
}

pub struct Spacers;

impl Feature for Spacers {
    fn id(&self) -> FeatureId {
        FeatureId::FinderSidebarSpacers
    }

    fn run(&mut self, _invocation: &Invocation, _host: &dyn Host) -> Result<Output> {
        let path = add_spacer(&paths::support_dir().join("Sidebar Spacers"))?;
        finder::reveal(std::slice::from_ref(&path))?;
        Ok(Output { text: None, paths: vec![path] })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::create::tests::Scratch;

    #[test]
    fn spacers_are_separate_and_invisible() {
        let dir = Scratch::new();
        let made = [(); 3].map(|()| add_spacer(&dir.0.join("spacers")).unwrap());
        assert!(made[0] != made[1] && made[1] != made[2] && made[0] != made[2]);
        for path in made {
            let name = path.file_name().unwrap().to_str().unwrap().to_owned();
            assert!(!name.is_empty() && name.chars().all(char::is_whitespace));
        }
    }
}
