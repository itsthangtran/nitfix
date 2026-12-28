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
        // SAFETY: Constants that Foundation sets before our code runs and never changes.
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
        // SAFETY: `value` takes any object, and the binding retains what the call stores. Its type is
        // checked below.
        unsafe { url.getResourceValue_forKey_error(&mut value, key) }.ok()?;
        Some(value?.downcast::<NSNumber>().ok()?.as_bool())
    };
    // SAFETY: Constants that Foundation sets before our code runs and never changes.
    unsafe {
        is(NSURLVolumeIsLocalKey) == Some(true)
            && is(NSURLVolumeIsRootFileSystemKey) != Some(true)
            && is(NSURLVolumeIsBrowsableKey) != Some(false)
            && (is(NSURLVolumeIsEjectableKey) == Some(true)
                || is(NSURLVolumeIsRemovableKey) == Some(true)
                || is(NSURLVolumeIsInternalKey) == Some(false))
    }
}

/// Unmounts a volume and the other partitions of its disk, and ejects the disk. Blocks for up to
/// a minute and never shows a dialog.
pub fn unmount(volume: &Path) -> Result<()> {
    let url: Retained<NSURL> =
        NSURL::from_file_path(volume).ok_or_else(|| anyhow!("{} is not a valid path", volume.display()))?;
    let options = NSFileManagerUnmountOptions::WithoutUI | NSFileManagerUnmountOptions::AllPartitionsAndEjectDisk;
    let (tx, rx) = mpsc::channel();
    let done = RcBlock::new(move |error: *mut NSError| {
        // SAFETY: Null, or an error that Foundation keeps alive until the block returns.
        let _ = tx.send(unsafe { error.as_ref() }.map(|error| error.localizedDescription().to_string()));
    });
    // SAFETY: The block may run on any thread and after we stopped waiting: it owns its `Sender`, which
    // is `Send`, and Foundation keeps a copy of the block. It takes the nullable error it is given.
    unsafe { NSFileManager::defaultManager().unmountVolumeAtURL_options_completionHandler(&url, options, &done) };
    match rx.recv_timeout(UNMOUNT_TIMEOUT) {
        Ok(None) => Ok(()),
        Ok(Some(message)) => bail!(message),
        Err(_) => bail!("The disk did not respond"),
    }
}

/// Stops a running Time Machine backup, which keeps its disk busy.
pub fn stop_backup() -> Result<()> {
    let limit = Duration::from_secs(20);
    let status = process::run("/usr/bin/tmutil", &["status"], limit)?;
    if status.contains("Running = 1") {
        process::run("/usr/bin/tmutil", &["stopbackup"], limit)?;
    }
    Ok(())
}
