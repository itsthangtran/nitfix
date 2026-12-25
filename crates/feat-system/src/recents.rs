//! Clears the lists behind the Recent Items menu.

use anyhow::{Context, Result, bail};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output};
use nitfix_platform::{paths, process};
use std::{fs, path::Path, time::Duration};

const LISTS: [&str; 4] = ["RecentApplications", "RecentDocuments", "RecentServers", "RecentHosts"];

fn is_list(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("com.apple.LSSharedFileList.") else { return false };
    rest.split_once('.').is_some_and(|(list, kind)| {
        LISTS.contains(&list)
            && kind.strip_prefix("sfl").is_some_and(|version| version.chars().all(|c| c.is_ascii_digit()))
    })
}

/// Removes the lists and keeps everything else, such as Finder favorites. Tries every list
/// before it reports a problem.
fn clear(folder: &Path) -> Result<usize> {
    let mut removed = 0;
    let mut problem = None;
    for entry in fs::read_dir(folder).with_context(|| format!("Reading {}", folder.display()))? {
        let entry = entry?;
        // A folder or a link with this name is not a list macOS made.
        if !is_list(&entry.file_name().to_string_lossy()) || !entry.file_type()?.is_file() {
            continue;
        }
        match fs::remove_file(entry.path()) {
            Ok(()) => removed += 1,
            Err(error) => problem = Some(error),
        }
    }
    match problem {
        Some(error) => Err(error).context("Some recent items could not be cleared"),
        None => Ok(removed),
    }
}

pub struct ClearRecents;

impl Feature for ClearRecents {
    fn id(&self) -> FeatureId {
        FeatureId::ClearRecentItems
    }

    fn run(&mut self, _invocation: &Invocation, _host: &dyn Host) -> Result<Output> {
        let cleared = clear(&paths::home().join("Library/Application Support/com.apple.sharedfilelist"));
        // The service keeps the lists in memory. Ending it at once stops it from saving them again.
        let service = process::output("/usr/bin/killall", &["-KILL", "sharedfilelistd"], Duration::from_secs(5))?;
        cleared?;
        if service.code != Some(0) && !service.stderr.contains("No matching processes") {
            bail!("The recent items service did not restart: {}", service.stderr);
        }
        Ok(Output::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn only_the_recent_lists_go_away() -> Result<()> {
        let folder = std::env::temp_dir().join(format!("nitfix-recents-{}", std::process::id()));
        fs::create_dir_all(folder.join("com.apple.LSSharedFileList.ApplicationRecentDocuments"))?;
        fs::create_dir_all(folder.join("com.apple.LSSharedFileList.RecentHosts.sfl4"))?;
        let write = |name: &str| fs::write(folder.join(name), "x");
        let keep = [
            "com.apple.LSSharedFileList.FavoriteItems.sfl4",
            "com.apple.LSSharedFileList.RecentDocuments.backup",
            "notes.txt",
        ];
        let lists =
            ["com.apple.LSSharedFileList.RecentDocuments.sfl4", "com.apple.LSSharedFileList.RecentApplications.sfl"];
        for name in keep.iter().chain(&lists) {
            write(name)?;
        }
        symlink(folder.join("notes.txt"), folder.join("com.apple.LSSharedFileList.RecentServers.sfl4"))?;

        assert_eq!(clear(&folder)?, 2);
        assert!(keep.iter().all(|name| folder.join(name).exists()));
        assert!(!lists.iter().any(|name| folder.join(name).exists()));
        assert!(folder.join("com.apple.LSSharedFileList.RecentServers.sfl4").is_symlink());
        assert!(folder.join("com.apple.LSSharedFileList.RecentHosts.sfl4").is_dir());
        assert!(clear(&folder.join("missing")).is_err());
        fs::remove_dir_all(&folder)?;
        Ok(())
    }
}
