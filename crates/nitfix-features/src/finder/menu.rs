//! What the items in the Finder menu have in common, and Copy Path.

use crate::finder::extension;
use anyhow::{Result, bail};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output, ipc::MenuEntry, settings::OptionSpec};
use nitfix_platform::{file_meta, pasteboard};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// An item in the Finder menu.
pub struct Item {
    pub id: FeatureId,
    pub entries: fn(&Invocation, &Value) -> Vec<MenuEntry>,
    pub run: fn(&Invocation) -> Result<()>,
    pub options: fn() -> Vec<OptionSpec>,
}

impl Feature for Item {
    fn id(&self) -> FeatureId {
        self.id
    }

    fn enable(&mut self, _host: &dyn Host) -> Result<()> {
        extension::turn_on()
    }

    fn run(&mut self, invocation: &Invocation, _host: &dyn Host) -> Result<Output> {
        (self.run)(invocation)?;
        Ok(Output::default())
    }

    fn finder_entries(&mut self, invocation: &Invocation, host: &dyn Host) -> Vec<MenuEntry> {
        (self.entries)(invocation, &host.options(self.id))
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        (self.options)()
    }
}

pub fn entry(id: FeatureId, title: impl Into<String>, symbol: &str) -> MenuEntry {
    MenuEntry { id, title: title.into(), arg: Value::Null, symbol: Some(symbol.into()), children: Vec::new() }
}

/// The selected items, or the folder whose empty area was clicked.
pub fn targets(invocation: &Invocation) -> &[PathBuf] {
    if invocation.paths.is_empty() { invocation.container.as_slice() } else { &invocation.paths }
}

pub fn chosen(invocation: &Invocation) -> Result<&[PathBuf]> {
    let targets = targets(invocation);
    if targets.is_empty() { bail!("Select something in Finder first") } else { Ok(targets) }
}

/// Also true for a link to a folder, but not for a folder that Finder shows as one file.
pub fn is_folder(path: &Path) -> bool {
    // Every package has an extension, which saves asking the system about ordinary folders.
    path.is_dir() && !(path.extension().is_some() && file_meta::is_package(path))
}

pub const COPY_PATH: Item = Item {
    id: FeatureId::FinderMenuCopyPath,
    entries: |invocation, _| {
        let id = FeatureId::FinderMenuCopyPath;
        let shown = !targets(invocation).is_empty();
        shown.then(|| entry(id, id.descriptor().title, "doc.on.clipboard")).into_iter().collect()
    },
    run: |invocation| pasteboard::set_text(&lines(chosen(invocation)?)),
    options: Vec::new,
};

fn lines(paths: &[PathBuf]) -> String {
    paths.iter().map(|path| path.to_string_lossy()).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_per_line_or_the_open_folder() -> Result<()> {
        let mut invocation = Invocation { container: Some("/a b".into()), ..Invocation::default() };
        assert_eq!(lines(chosen(&invocation)?), "/a b");
        invocation.paths = vec!["/a b/é.txt".into(), "/a b/c".into()];
        assert_eq!(lines(chosen(&invocation)?), "/a b/é.txt\n/a b/c");
        assert!(chosen(&Invocation::default()).is_err());
        Ok(())
    }
}
