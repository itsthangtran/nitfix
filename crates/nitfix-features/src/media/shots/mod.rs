//! The system screenshot settings and what happens to new screenshots.

pub mod copy;
mod intake;
pub mod preview;

use nitfix_platform::{defaults::Domain, paths};
use serde_json::Value;
use std::path::PathBuf;

fn domain() -> Domain {
    Domain::app("com.apple.screencapture")
}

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
        let text = |key| read(key)?.as_str().filter(|text| !text.is_empty()).map(str::to_owned);
        let folder = text("location-screenshot").or_else(|| text("location")).unwrap_or_else(|| "~/Desktop".into());
        Self {
            folder: match folder.strip_prefix("~/") {
                Some(rest) => paths::home().join(rest),
                None if folder == "~" => paths::home(),
                None => folder.into(),
            },
            to_folder: text("target-screenshot").or_else(|| text("target")).is_none_or(|target| target == "file"),
            name: text("name"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(settings: Value) -> Prefs {
        Prefs::from(|key| settings.get(key).cloned())
    }

    #[test]
    fn screenshot_settings_follow_the_system_fallbacks() {
        let plain = read(json!({}));
        assert_eq!((plain.folder, plain.to_folder), (paths::home().join("Desktop"), true));
        assert_eq!(read(json!({"location": "~/Shots"})).folder, paths::home().join("Shots"));
        assert_eq!(read(json!({"location": "~"})).folder, paths::home());
        assert_eq!(read(json!({"location": "/a", "location-screenshot": "/b"})).folder, PathBuf::from("/b"));
        assert!(!read(json!({"target": "clipboard"})).to_folder);
        assert!(read(json!({"target": "clipboard", "target-screenshot": "file"})).to_folder);
    }
}
