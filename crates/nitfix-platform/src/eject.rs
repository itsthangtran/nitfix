//! Mounted disks and ejecting them.

use crate::process;
use anyhow::{Result, anyhow, bail};
use block2::RcBlock;
use objc2::{rc::Retained, rc::autoreleasepool};
use objc2_foundation::{
    NSArray, NSError, NSFileManager, NSFileManagerUnmountOptions, NSNumber, NSURL, NSURLResourceKey,
    NSURLVolumeIsBrowsableKey, NSURLVolumeIsEjectableKey, NSURLVolumeIsInternalKey, NSURLVolumeIsLocalKey,
    NSURLVolumeIsRemovableKey, NSURLVolumeIsRootFileSystemKey, NSVolumeEnumerationOptions,
};
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
    time::Duration,
};

const UNMOUNT_TIMEOUT: Duration = Duration::from_secs(60);

/// Local disks a person can remove: USB drives, memory cards and disk images. Not the startup
/// disk, hidden system volumes or network folders.
pub fn volumes() -> Vec<PathBuf> {
    autoreleasepool(|_| {
        let keys = unsafe {
            NSArray::from_slice(&[
                NSURLVolumeIsLocalKey,
                NSURLVolumeIsRootFileSystemKey,
                NSURLVolumeIsBrowsableKey,
                NSURLVolumeIsEjectableKey,
                NSURLVolumeIsRemovableKey,
                NSURLVolumeIsInternalKey,
            ])
        };
        let all = NSFileManager::defaultManager().mountedVolumeURLsIncludingResourceValuesForKeys_options(
            Some(&keys),
            NSVolumeEnumerationOptions::SkipHiddenVolumes,
        );
        all.iter().flatten().filter(|url| removable(url)).filter_map(|url| url.to_file_path()).collect()
    })
}

fn removable(url: &NSURL) -> bool {
    let is = |key: &NSURLResourceKey| -> Option<bool> {
        let mut value = None;
        unsafe { url.getResourceValue_forKey_error(&mut value, key) }.ok()?;
        Some(value?.downcast::<NSNumber>().ok()?.as_bool())
    };
    unsafe {
        is(NSURLVolumeIsLocalKey) == Some(true)
            && is(NSURLVolumeIsRootFileSystemKey) != Some(true)
            && is(NSURLVolumeIsBrowsableKey) != Some(false)
            && (is(NSURLVolumeIsEjectableKey) == Some(true)
                || is(NSURLVolumeIsRemovableKey) == Some(true)
                || is(NSURLVolumeIsInternalKey) == Some(false))
    }
}

/// Unmounts a volume. `whole_disk` also unmounts its other partitions and ejects the disk.
/// Blocks for up to a minute and never shows a dialog.
pub fn unmount(volume: &Path, whole_disk: bool) -> Result<()> {
    let url: Retained<NSURL> =
        NSURL::from_file_path(volume).ok_or_else(|| anyhow!("{} is not a valid path", volume.display()))?;
    let mut options = NSFileManagerUnmountOptions::WithoutUI;
    if whole_disk {
        options |= NSFileManagerUnmountOptions::AllPartitionsAndEjectDisk;
    }
    let (tx, rx) = mpsc::channel();
    let done = RcBlock::new(move |error: *mut NSError| {
        let _ = tx.send(unsafe { error.as_ref() }.map(|error| error.localizedDescription().to_string()));
    });
    unsafe { NSFileManager::defaultManager().unmountVolumeAtURL_options_completionHandler(&url, options, &done) };
    match rx.recv_timeout(UNMOUNT_TIMEOUT) {
        Ok(None) => Ok(()),
        Ok(Some(message)) => bail!(message),
        Err(_) => bail!("The disk did not respond"),
    }
}

/// The physical disk that holds a volume, such as `disk4`. Volumes with the same one leave together.
pub fn disk(volume: &Path) -> Result<String> {
    let info = process::run("/usr/sbin/diskutil", &["info".as_ref(), volume.as_os_str()], Duration::from_secs(20))?;
    parse_disk(&info).ok_or_else(|| anyhow!("The disk of {} is unknown", volume.display()))
}

fn parse_disk(info: &str) -> Option<String> {
    let field = |name: &str| {
        info.lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            (key.trim() == name).then(|| value.trim().to_owned())
        })
    };
    let device = field("APFS Physical Store").or_else(|| field("Part of Whole"))?;
    let digits = device.strip_prefix("disk")?.find(|c: char| !c.is_ascii_digit()).map_or(device.len(), |at| at + 4);
    Some(device[..digits].to_owned())
}

/// Stops a running Time Machine backup, which keeps its disk busy. Returns whether one ran.
pub fn stop_backup() -> Result<bool> {
    let limit = Duration::from_secs(20);
    let status = process::run("/usr/bin/tmutil", &["status"], limit)?;
    if !status.contains("Running = 1") {
        return Ok(false);
    }
    process::run("/usr/bin/tmutil", &["stopbackup"], limit)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::parse_disk;

    #[test]
    fn volumes_of_one_apfs_container_share_the_physical_disk() {
        let apfs = "   Device Identifier:         disk7s1\n   Part of Whole:             disk7\n   APFS Physical Store:       disk6s2\n";
        assert_eq!(parse_disk(apfs).as_deref(), Some("disk6"));
        assert_eq!(parse_disk("   Part of Whole:             disk12\n").as_deref(), Some("disk12"));
        assert_eq!(parse_disk("no such disk"), None);
    }
}
