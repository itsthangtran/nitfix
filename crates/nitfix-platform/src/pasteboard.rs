//! The general clipboard.

use anyhow::{Result, bail};
use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
use objc2_foundation::{NSData, NSString};

pub fn change_count() -> i64 {
    autoreleasepool(|_| NSPasteboard::generalPasteboard().changeCount() as i64)
}

/// Each setter replaces the whole clipboard.
pub fn set_text(text: &str) -> Result<()> {
    autoreleasepool(|_| {
        let board = NSPasteboard::generalPasteboard();
        board.clearContents();
        // SAFETY: A constant that AppKit sets before our code runs and never changes.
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
