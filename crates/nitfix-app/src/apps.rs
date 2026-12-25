//! Finds an app's bundle id from its path, and its name from its bundle id.

use anyhow::{Context, Result, bail};
use std::{path::Path, process::Command};

pub fn bundle_id(app: &Path) -> Result<String> {
    let output = Command::new("/usr/bin/plutil")
        .args(["-extract", "CFBundleIdentifier", "raw", "-o", "-"])
        .arg(app.join("Contents/Info.plist"))
        .output()
        .context("could not run plutil")?;
    let id = String::from_utf8(output.stdout)?.trim().to_owned();
    if !output.status.success() || id.is_empty() {
        bail!("{} is not an app Nitfix can recognize", display_name(app));
    }
    Ok(id)
}

/// The name Finder shows, taken from the first copy Spotlight knows.
pub fn name_of(bundle: &str) -> Option<String> {
    let plain = bundle.bytes().all(|byte| byte.is_ascii_alphanumeric() || b".-_".contains(&byte));
    if !plain {
        return None;
    }
    let query = format!("kMDItemCFBundleIdentifier == '{bundle}'");
    let output = Command::new("/usr/bin/mdfind").arg(query).output().ok()?;
    let paths = String::from_utf8(output.stdout).ok()?;
    paths.lines().next().map(|path| display_name(Path::new(path)))
}

pub fn display_name(app: &Path) -> String {
    app.file_stem().unwrap_or(app.as_os_str()).to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_real_bundle_and_rejects_a_plain_folder() {
        assert_eq!(bundle_id(Path::new("/System/Library/CoreServices/Finder.app")).unwrap(), "com.apple.finder");
        assert!(bundle_id(Path::new("/usr")).is_err());
    }
}
