//! Asks Finder what the user is looking at. Needs the Automation permission, except `reveal`.
//! Finder menu items get their paths in the `Invocation` instead.

use crate::process::{ScriptError, osascript};
use anyhow::{Result, anyhow};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSArray, NSURL};
use std::{path::PathBuf, time::Duration};

const TIMEOUT: Duration = Duration::from_secs(5);
/// ASCII record separator; a newline may be part of a file name.
const SEPARATOR: char = '\u{1e}';

const SELECTION: &str = r#"tell application "Finder" to set picked to selection as alias list
set found to {}
repeat with one in picked
    set end of found to POSIX path of one
end repeat
set AppleScript's text item delimiters to character id 30
return found as text"#;

const TARGET: &str = r#"tell application "Finder" to return POSIX path of (insertion location as alias)"#;

/// Selected items in the front window or on the desktop.
pub fn selection() -> std::result::Result<Vec<PathBuf>, ScriptError> {
    Ok(parse(&osascript(SELECTION, &[], TIMEOUT)?))
}

/// The folder where a paste would land: the front window, or the desktop.
pub fn target_folder() -> std::result::Result<PathBuf, ScriptError> {
    let text = osascript(TARGET, &[], TIMEOUT)?;
    parse(&text).pop().ok_or(ScriptError::Failed { code: 0, message: "Finder has no open folder".into() })
}

/// Shows and selects items in Finder.
pub fn reveal(paths: &[PathBuf]) -> Result<()> {
    let urls = paths
        .iter()
        .map(|path| NSURL::from_file_path(path).ok_or_else(|| anyhow!("{} is not a valid path", path.display())))
        .collect::<Result<Vec<_>>>()?;
    NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&urls));
    Ok(())
}

fn parse(text: &str) -> Vec<PathBuf> {
    text.split(SEPARATOR)
        .filter(|path| !path.is_empty())
        // Finder ends folders with a slash.
        .map(|path| PathBuf::from(if path.len() > 1 { path.trim_end_matches('/') } else { path }))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::parse;
    use std::path::PathBuf;

    #[test]
    fn paths_keep_newlines_and_lose_the_folder_slash() {
        assert_eq!(parse("/a/b\nc\u{1e}/d/"), [PathBuf::from("/a/b\nc"), PathBuf::from("/d")]);
        assert_eq!(parse("/"), [PathBuf::from("/")]);
        assert!(parse("").is_empty());
    }
}
