//! The general clipboard.

use anyhow::{Result, bail};
use objc2::{
    ClassType,
    rc::autoreleasepool,
    runtime::{AnyClass, AnyObject},
};
use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString, NSPasteboardURLReadingFileURLsOnlyKey};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSNumber, NSString, NSURL};
use std::path::PathBuf;

pub fn change_count() -> i64 {
    autoreleasepool(|_| NSPasteboard::generalPasteboard().changeCount() as i64)
}

/// Each setter replaces the whole clipboard.
pub fn set_text(text: &str) -> Result<()> {
    autoreleasepool(|_| {
        let board = NSPasteboard::generalPasteboard();
        board.clearContents();
        written(board.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString }))
    })
}

/// Several representations of one item, as `(type identifier, bytes)`.
pub fn set_data(items: &[(&str, &[u8])]) -> Result<()> {
    autoreleasepool(|_| {
        let board = NSPasteboard::generalPasteboard();
        board.clearContents();
        items.iter().try_for_each(|(kind, bytes)| {
            written(board.setData_forType(Some(&NSData::with_bytes(bytes)), &NSString::from_str(kind)))
        })
    })
}

fn written(done: bool) -> Result<()> {
    if done { Ok(()) } else { bail!("The clipboard could not be changed") }
}

pub(crate) fn read_paths(board: &NSPasteboard) -> Vec<PathBuf> {
    let classes: &[&AnyClass] = &[NSURL::class()];
    let yes = NSNumber::new_bool(true);
    let yes: &AnyObject = &yes;
    let options = NSDictionary::from_slices(&[unsafe { NSPasteboardURLReadingFileURLsOnlyKey }], &[yes]);
    let objects = unsafe { board.readObjectsForClasses_options(&NSArray::from_slice(classes), Some(&options)) };
    objects
        .map(|objects| objects.iter().filter_map(|object| object.downcast::<NSURL>().ok()?.to_file_path()).collect())
        .unwrap_or_default()
}
