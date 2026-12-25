//! What Finder and Spotlight know about a file, and moves that never replace anything.

use crate::file_meta::{rename_new, set_xattr, xattr};
use anyhow::{Result, anyhow};
use objc2::rc::autoreleasepool;
use objc2_foundation::{
    NSArray, NSData, NSFileManager, NSPropertyListFormat, NSPropertyListMutabilityOptions, NSPropertyListSerialization,
    NSString, NSURL,
};
use std::{io, path::Path, ptr};

const KEYWORDS: &str = "com.apple.metadata:kMDItemKeywords";

/// Whether a screenshot tool marked the file as a capture.
pub fn is_capture(path: &Path) -> bool {
    xattr(path, "com.apple.metadata:kMDItemIsScreenCapture").is_some()
}

/// Whether the file came from the web or another Mac.
pub fn is_download(path: &Path) -> bool {
    xattr(path, "com.apple.metadata:kMDItemWhereFroms").is_some()
}

pub fn keywords(path: &Path) -> Vec<String> {
    autoreleasepool(|_| {
        let bytes = xattr(path, KEYWORDS)?;
        let list = unsafe {
            NSPropertyListSerialization::propertyListWithData_options_format_error(
                &NSData::with_bytes(&bytes),
                NSPropertyListMutabilityOptions(0),
                ptr::null_mut(),
            )
        };
        let list = list.ok()?.downcast::<NSArray>().ok()?;
        Some(list.iter().filter_map(|word| word.downcast::<NSString>().ok()).map(|word| word.to_string()).collect())
    })
    .unwrap_or_default()
}

/// Adds a Spotlight keyword and keeps the ones the file has.
pub fn add_keyword(path: &Path, word: &str) -> Result<()> {
    let mut words = keywords(path);
    if words.iter().any(|known| known == word) {
        return Ok(());
    }
    words.push(word.to_owned());
    autoreleasepool(|_| {
        let words: Vec<_> = words.iter().map(|word| NSString::from_str(word)).collect();
        let words = NSArray::from_retained_slice(&words);
        let data = unsafe {
            NSPropertyListSerialization::dataWithPropertyList_format_options_error(
                &words,
                NSPropertyListFormat::BinaryFormat_v1_0,
                0,
            )
        }
        .map_err(|error| anyhow!("{}", error.localizedDescription()))?;
        set_xattr(path, KEYWORDS, &data.to_vec())
    })
}

/// Moves a file, also to another disk, with everything Finder knows about it. Never replaces an
/// item: when `to` exists the error is `AlreadyExists` and both stay as they are.
pub fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    match rename_new(from, to) {
        Err(error) if error.raw_os_error() == Some(libc::EXDEV) => {}
        result => return result,
    }
    if to.symlink_metadata().is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    // Copies to the other disk first, removes the original only after that worked, and refuses to
    // replace an item that appeared meanwhile.
    let across = |path| NSURL::from_file_path(path).ok_or(io::ErrorKind::InvalidInput);
    NSFileManager::defaultManager()
        .moveItemAtURL_toURL_error(&*across(from)?, &*across(to)?)
        .map_err(|error| io::Error::other(error.localizedDescription().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn metadata_is_added_without_losing_what_was_there() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("nitfix-meta-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let file = dir.join("shot.png");
        fs::write(&file, "x")?;
        add_keyword(&file, "Safari")?;
        add_keyword(&file, "Mail")?;
        add_keyword(&file, "Safari")?;
        assert_eq!(keywords(&file), ["Safari", "Mail"]);
        assert!(!is_capture(&file));
        let moved = dir.join("renamed.png");
        move_new(&file, &moved)?;
        assert_eq!(keywords(&moved), ["Safari", "Mail"]);
        fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn a_move_never_replaces_an_item() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("nitfix-move-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let (from, to, link) = (dir.join("a"), dir.join("b"), dir.join("link"));
        fs::write(&from, "new")?;
        fs::write(&to, "old")?;
        std::os::unix::fs::symlink(dir.join("missing"), &link)?;
        for taken in [&to, &link] {
            assert_eq!(move_new(&from, taken).expect_err("must fail").kind(), io::ErrorKind::AlreadyExists);
        }
        assert_eq!((fs::read_to_string(&from)?, fs::read_to_string(&to)?), ("new".into(), "old".into()));
        fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
