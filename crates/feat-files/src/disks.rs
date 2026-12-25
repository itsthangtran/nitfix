//! Eject all disks and empty the Trash.

use crate::{
    files,
    jobs::Cancelled,
    tool::{Spec, Task, count, flag, list, name, option, said, switch},
};
use anyhow::Result;
use nitfix_core::{Output, settings::Control};
use nitfix_platform::{eject, panels, process};
use std::{
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

pub const EJECT: Spec =
    Spec::new(eject_run).without_files().options(|_| vec![option("excluded", "Never eject", Control::FolderList)]);
pub const EMPTY_TRASH: Spec =
    Spec::new(empty_trash_run).without_files().options(|_| vec![switch("confirm", "Ask before emptying", false)]);

const TRIES: usize = 4;
const PAUSE: Duration = Duration::from_secs(2);

/// A disk is excluded by its folder in Volumes, also when that was picked under another path.
fn is_excluded(volume: &Path, excluded: &[String]) -> bool {
    excluded.iter().any(|entry| {
        let entry = Path::new(entry.trim_end_matches('/'));
        volume == entry
            || (entry.starts_with("/Volumes") && entry.starts_with(volume))
            || entry.to_str() == volume.file_name().and_then(|name| name.to_str())
    })
}

/// What to unmount, and whether the whole disk may go with it. A disk that also holds an
/// excluded volume must stay attached.
fn plan(volumes: Vec<PathBuf>, excluded: &[String], disk: impl Fn(&Path) -> Option<String>) -> Vec<(PathBuf, bool)> {
    let (kept, leaving): (Vec<_>, Vec<_>) = volumes.into_iter().partition(|volume| is_excluded(volume, excluded));
    if kept.is_empty() {
        return leaving.into_iter().map(|volume| (volume, true)).collect();
    }
    let kept: Vec<_> = kept.iter().map(|volume| disk(volume)).collect();
    // When a disk cannot be told apart, assume it is shared.
    let alone = |volume: &Path| {
        disk(volume).is_some_and(|disk| kept.iter().all(|other| other.as_ref().is_some_and(|other| *other != disk)))
    };
    leaving.into_iter().map(|volume| (alone(&volume), volume)).map(|(alone, volume)| (volume, alone)).collect()
}

fn eject_one(volume: &Path, whole: bool) -> Result<()> {
    let mut last = Ok(());
    for attempt in 0..TRIES {
        // An earlier partition of the same disk may have taken this one along.
        if !eject::volumes().iter().any(|mounted| mounted == volume) {
            return Ok(());
        }
        last = eject::unmount(volume, whole);
        if last.is_ok() {
            return last;
        }
        if attempt == 0 {
            // A backup holds its disk until it has stopped.
            eject::stop_backup()?;
        }
        if attempt + 1 < TRIES {
            thread::sleep(PAUSE);
        }
    }
    last
}

fn eject_run(task: &Task) -> Result<Output> {
    let excluded = list(&task.options, "excluded").unwrap_or_default();
    let plan = plan(eject::volumes(), &excluded, |volume| eject::disk(volume).ok());
    if plan.is_empty() {
        return Ok(said("No disks to eject"));
    }
    let mut failed = Vec::new();
    let mut ejected = Vec::new();
    for (volume, whole) in &plan {
        match eject_one(volume, *whole) {
            Ok(()) => ejected.push(name(volume)),
            Err(error) => failed.push(format!("{}: {error:#}", name(volume))),
        }
    }
    files::summarize(failed)?;
    Ok(said(format!("Ejected {}", ejected.join(", "))))
}

const COUNT_TRASH: &str = r#"tell application "Finder" to return count of items of trash"#;
/// Finder would otherwise ask on its own; its setting is put back even when emptying fails.
const EMPTY_TRASH_SCRIPT: &str = r#"tell application "Finder"
set warned to warns before emptying of trash
if warned then set warns before emptying of trash to false
try
with timeout of 3600 seconds
empty trash
end timeout
on error message number code
if warned then set warns before emptying of trash to true
error message number code
end try
if warned then set warns before emptying of trash to true
end tell"#;

fn empty_trash_run(task: &Task) -> Result<Output> {
    let items: usize = process::osascript(COUNT_TRASH, &[], Duration::from_secs(60))?.trim().parse().unwrap_or(1);
    if items == 0 {
        return Ok(said("The Trash is empty"));
    }
    if flag(&task.options, "confirm", false) && !flag(&task.args, "confirmed", false) {
        let message = format!("{} will be deleted for good.", count(items, "item"));
        if !panels::confirm("Empty the Trash?", &message, "Empty Trash")? {
            return Err(Cancelled.into());
        }
    }
    process::osascript(EMPTY_TRASH_SCRIPT, &[], Duration::from_secs(3660))?;
    Ok(said(format!("Deleted {}", count(items, "item"))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disk_with_an_excluded_partition_stays_attached() {
        let volumes = ["/Volumes/A1", "/Volumes/A2", "/Volumes/B", "/Volumes/Unknown"].map(PathBuf::from).to_vec();
        let disk = |volume: &Path| match volume.to_str() {
            Some("/Volumes/A1" | "/Volumes/A2") => Some("disk4".to_owned()),
            Some("/Volumes/B") => Some("disk5".to_owned()),
            _ => None,
        };
        let shown = |plan: Vec<(PathBuf, bool)>| {
            plan.into_iter().map(|(volume, whole)| (name(&volume), whole)).collect::<Vec<_>>()
        };
        assert_eq!(
            shown(plan(volumes.clone(), &["/Volumes/A1".into()], disk)),
            [("A2".to_owned(), false), ("B".to_owned(), true), ("Unknown".to_owned(), false)]
        );
        assert!(plan(volumes, &[], disk).iter().all(|(_, whole)| *whole));
    }

    #[test]
    fn disks_are_excluded_by_folder_or_name() {
        let volume = Path::new("/Volumes/Backup");
        assert!(is_excluded(volume, &["/Volumes/Backup/".into()]));
        assert!(is_excluded(volume, &["Backup".into()]));
        assert!(is_excluded(volume, &["/Volumes/Backup/Photos".into()]));
        assert!(!is_excluded(volume, &["/Volumes/Backup 2".into(), "/Volumes".into()]));
    }
}
