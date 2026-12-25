//! The system screenshot settings and everything that follows new screenshots.

pub mod archive;
pub mod copy;
mod intake;
pub mod latest;
pub mod naming;
pub mod preview;

use crate::{
    options,
    state::{Setting, StateFile},
};
use anyhow::{Result, bail};
use nitfix_core::{Feature, FeatureId, Host};
use nitfix_platform::{
    defaults::{self, Domain},
    paths, spotlight_meta,
};
use serde_json::{Value, json};
use std::{
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
};

const PICTURES: [&str; 9] = ["png", "jpg", "jpeg", "heic", "heif", "tiff", "tif", "gif", "webp"];
/// How file names of other screenshot tools begin.
const OTHER_TOOLS: [&str; 8] = ["CleanShot", "SCR-", "Shottr", "Monosnap", "Snagit", "Skitch", "Xnapper", "Kap "];
const UI: &str = "com.apple.screencaptureui";
const UI_PROCESS: &str = "screencaptureui";

fn domain() -> Domain {
    Domain::app("com.apple.screencapture")
}

#[derive(Clone, Debug, PartialEq)]
struct Prefs {
    folder: PathBuf,
    /// Off when screenshots go to the clipboard or an app.
    to_folder: bool,
    /// The user's own start of the file name.
    name: Option<String>,
}

impl Prefs {
    /// Read each time, because the user can change them from the screenshot toolbar.
    fn read() -> Self {
        Self::from(|key| domain().read(key).ok().flatten())
    }

    fn from(read: impl Fn(&str) -> Option<Value>) -> Self {
        let text = |keys: [&str; 2]| {
            keys.into_iter().find_map(|key| read(key)?.as_str().filter(|text| !text.is_empty()).map(str::to_owned))
        };
        Self {
            folder: text(["location-screenshot", "location"])
                .map_or_else(|| paths::home().join("Desktop"), |path| options::expand(&path)),
            to_folder: text(["target-screenshot", "target"]).is_none_or(|target| target == "file"),
            name: text(["name", "name"]),
        }
    }
}

pub fn is_picture(path: &Path) -> bool {
    path.extension()
        .and_then(OsStr::to_str)
        .is_some_and(|ending| PICTURES.iter().any(|known| known.eq_ignore_ascii_case(ending)))
}

fn is_hidden(path: &Path) -> bool {
    path.file_name().is_none_or(|name| name.as_encoded_bytes().starts_with(b"."))
}

/// Whether a picture that is already in the folder is a screenshot.
fn is_screenshot(path: &Path, own_name: Option<&str>) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    is_picture(path)
        && !is_hidden(path)
        && (spotlight_meta::is_capture(path)
            || OTHER_TOOLS.iter().any(|tool| name.starts_with(tool))
            || own_name.is_some_and(|own| name.starts_with(own)))
}

/// Moves `from` into `folder` as `stem.extension`, with a number when that name is taken.
fn move_numbered(from: &Path, folder: &Path, stem: &str, separator: &str, extension: &str) -> Result<PathBuf> {
    for number in 1..10_000 {
        let suffix = if number == 1 { String::new() } else { format!("{separator}{number}") };
        let ending = if extension.is_empty() { suffix } else { format!("{suffix}.{extension}") };
        let to = folder.join(format!("{}{ending}", shorten(stem, 255 - ending.len())));
        if to == from {
            return Ok(to);
        }
        match spotlight_meta::move_new(from, &to) {
            Ok(()) => return Ok(to),
            // Changing only the case of a name finds the file itself.
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
    }
    bail!("Too many files are named {stem}")
}

/// Cuts at a character boundary. macOS allows 255 bytes in a name.
fn shorten(text: &str, bytes: usize) -> &str {
    text[..text.floor_char_boundary(bytes)].trim_end()
}

fn pointer() -> Setting {
    Setting { domain: domain(), key: "showsCursor", saved: StateFile::new("screenshot-pointer") }
}

pub struct Pointer;

impl Feature for Pointer {
    fn id(&self) -> FeatureId {
        FeatureId::ScreenshotPointer
    }

    fn enable(&mut self, _: &dyn Host) -> Result<()> {
        if pointer().change(&json!(true))? {
            defaults::restart(UI_PROCESS);
        }
        Ok(())
    }

    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        if pointer().restore()? {
            defaults::restart(UI_PROCESS);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn read(settings: Value) -> Prefs {
        Prefs::from(|key| settings.get(key).cloned())
    }

    #[test]
    fn screenshot_settings_follow_the_system_fallbacks() {
        let plain = read(json!({}));
        assert_eq!((plain.folder, plain.to_folder), (paths::home().join("Desktop"), true));
        assert_eq!(read(json!({"location": "~/Shots"})).folder, paths::home().join("Shots"));
        assert_eq!(read(json!({"location": "/a", "location-screenshot": "/b"})).folder, PathBuf::from("/b"));
        assert!(!read(json!({"target": "clipboard"})).to_folder);
        assert!(read(json!({"target": "clipboard", "target-screenshot": "file"})).to_folder);
    }

    #[test]
    fn taken_names_get_a_number_and_nothing_is_replaced() -> Result<()> {
        let dir = std::env::temp_dir().canonicalize()?.join(format!("nitfix-numbers-{}", std::process::id()));
        fs::create_dir_all(dir.join("Chart 2.png"))?;
        fs::write(dir.join("Chart.png"), "mine")?;
        std::os::unix::fs::symlink("nowhere", dir.join("Chart 3.png"))?;
        fs::write(dir.join("shot.png"), "new")?;
        let moved = move_numbered(&dir.join("shot.png"), &dir, "Chart", " ", "png")?;
        assert_eq!(moved, dir.join("Chart 4.png"));
        assert_eq!(fs::read_to_string(moved)?, "new");
        assert_eq!(fs::read_to_string(dir.join("Chart.png"))?, "mine");
        assert_eq!(move_numbered(&dir.join("Chart.png"), &dir, "Chart", " ", "png")?, dir.join("Chart.png"));
        assert!(move_numbered(&dir.join("gone.png"), &dir, "Other", " ", "png").is_err());
        fs::write(dir.join("long.png"), "long")?;
        let long = move_numbered(&dir.join("long.png"), &dir, &"ế".repeat(200), " ", "png")?;
        assert!(long.file_name().is_some_and(|name| name.len() <= 255));
        fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
