//! The general clipboard.

use anyhow::{Result, anyhow, bail};
use objc2::{
    ClassType,
    rc::autoreleasepool,
    runtime::{AnyClass, AnyObject, ProtocolObject},
};
use objc2_app_kit::{
    NSPasteboard, NSPasteboardTypePNG, NSPasteboardTypeString, NSPasteboardURLReadingFileURLsOnlyKey,
    NSPasteboardWriting,
};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSNumber, NSString, NSURL};
use std::path::PathBuf;

pub fn change_count() -> i64 {
    autoreleasepool(|_| NSPasteboard::generalPasteboard().changeCount() as i64)
}

/// Uniform type identifiers of what is on the clipboard, richest first.
pub fn types() -> Vec<String> {
    autoreleasepool(|_| {
        NSPasteboard::generalPasteboard()
            .types()
            .map(|types| types.iter().map(|kind| kind.to_string()).collect())
            .unwrap_or_default()
    })
}

pub fn text() -> Option<String> {
    autoreleasepool(|_| read_text(&NSPasteboard::generalPasteboard()))
}

/// Copied files and folders.
pub fn paths() -> Vec<PathBuf> {
    autoreleasepool(|_| read_paths(&NSPasteboard::generalPasteboard()))
}

pub fn png() -> Option<Vec<u8>> {
    data(&unsafe { NSPasteboardTypePNG }.to_string())
}

pub fn data(kind: &str) -> Option<Vec<u8>> {
    autoreleasepool(|_| {
        NSPasteboard::generalPasteboard().dataForType(&NSString::from_str(kind)).map(|data| data.to_vec())
    })
}

pub fn clear() {
    NSPasteboard::generalPasteboard().clearContents();
}

/// Each setter replaces the whole clipboard.
pub fn set_text(text: &str) -> Result<()> {
    autoreleasepool(|_| write_text(&NSPasteboard::generalPasteboard(), text))
}

pub fn set_paths(paths: &[PathBuf]) -> Result<()> {
    autoreleasepool(|_| {
        let urls = paths
            .iter()
            .map(|path| {
                let url =
                    NSURL::from_file_path(path).ok_or_else(|| anyhow!("{} is not a valid path", path.display()))?;
                Ok(ProtocolObject::<dyn NSPasteboardWriting>::from_retained(url))
            })
            .collect::<Result<Vec<_>>>()?;
        let board = NSPasteboard::generalPasteboard();
        board.clearContents();
        written(board.writeObjects(&NSArray::from_retained_slice(&urls)))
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

pub(crate) fn read_text(board: &NSPasteboard) -> Option<String> {
    board.stringForType(unsafe { NSPasteboardTypeString }).map(|text| text.to_string())
}

pub(crate) fn write_text(board: &NSPasteboard, text: &str) -> Result<()> {
    board.clearContents();
    written(board.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString }))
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
