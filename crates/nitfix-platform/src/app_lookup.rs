//! Finds an installed app from what a person or a shortcut wrote.

use crate::{apps, file_meta};
use anyhow::{Result, anyhow, bail};
use std::{
    fs,
    path::{Path, PathBuf},
};

const FOLDERS: [&str; 5] = [
    "/Applications",
    "/Applications/Utilities",
    "/System/Applications",
    "/System/Applications/Utilities",
    "/System/Volumes/Preboot/Cryptexes/App/System/Applications",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    /// Every name the app goes by: its file name and the name Finder shows.
    pub names: Vec<String>,
    pub bundle: String,
}

/// The bundle id of the app with this name, bundle id or path.
pub fn find(text: &str) -> Result<String> {
    let text = text.trim();
    if text.contains('/') {
        return apps::bundle_id(Path::new(text)).ok_or_else(|| anyhow!("There is no app at {text}"));
    }
    if text.contains('.') && !text.contains(' ') && apps::locate(text).is_some() {
        return Ok(text.to_owned());
    }
    pick(text, &installed())
}

/// The only candidate with this name or bundle id. An unknown or shared name is an error.
pub fn pick(text: &str, candidates: &[Candidate]) -> Result<String> {
    let wanted = text.trim().to_lowercase();
    let wanted = wanted.strip_suffix(".app").unwrap_or(&wanted);
    let mut found: Vec<&str> = candidates
        .iter()
        .filter(|app| {
            app.bundle.to_lowercase() == wanted
                || app.names.iter().any(|name| {
                    let name = name.to_lowercase();
                    name.strip_suffix(".app").unwrap_or(&name) == wanted
                })
        })
        .map(|app| app.bundle.as_str())
        .collect();
    found.sort_unstable();
    found.dedup();
    match found[..] {
        [one] => Ok(one.to_owned()),
        [] => bail!("“{}” is not an installed app", text.trim()),
        _ => bail!("“{}” can mean {}. Use one of these identifiers instead", text.trim(), found.join(" or ")),
    }
}

fn installed() -> Vec<Candidate> {
    let home = std::env::home_dir().map(|home| home.join("Applications"));
    let folders = FOLDERS.iter().map(PathBuf::from).chain(home);
    // A folder may be missing, such as the one in the home folder.
    folders
        .filter_map(|folder| fs::read_dir(folder).ok())
        .flatten()
        .flatten()
        .filter_map(|app| describe(&app.path()))
        .collect()
}

fn describe(app: &Path) -> Option<Candidate> {
    if app.extension()? != "app" {
        return None;
    }
    let file = app.file_stem()?.to_string_lossy().into_owned();
    Some(Candidate { names: vec![file, file_meta::display_name(app)], bundle: apps::bundle_id(app)? })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(names: &[&str], bundle: &str) -> Candidate {
        Candidate { names: names.iter().map(|name| (*name).to_owned()).collect(), bundle: bundle.into() }
    }

    #[test]
    fn a_name_or_identifier_finds_its_app() -> Result<()> {
        let apps = [app(&["TextEdit", "Trình soạn thảo"], "com.apple.TextEdit"), app(&["Mail"], "com.apple.mail")];
        for text in ["TextEdit", " textedit ", "TextEdit.app", "trình soạn thảo", "COM.APPLE.textedit"] {
            assert_eq!(pick(text, &apps)?, "com.apple.TextEdit", "{text}");
        }
        Ok(())
    }

    #[test]
    fn unknown_and_shared_names_are_errors() {
        let apps = [app(&["Editor"], "com.a"), app(&["Editor"], "com.b"), app(&["Mail"], "com.apple.mail")];
        let shared = pick("Editor", &apps).expect_err("shared").to_string();
        assert!(shared.contains("com.a") && shared.contains("com.b"), "{shared}");
        for text in ["", "Edit", "Editors"] {
            assert!(pick(text, &apps).is_err(), "{text}");
        }
    }

    #[test]
    fn copies_of_one_app_are_the_same_app() -> Result<()> {
        assert_eq!(pick("Editor", &[app(&["Editor"], "com.a"), app(&["Editor"], "com.a")])?, "com.a");
        Ok(())
    }

    #[test]
    fn installed_apps_are_found_by_name_identifier_and_path() -> Result<()> {
        for text in ["TextEdit", "com.apple.TextEdit", "/System/Applications/TextEdit.app"] {
            assert_eq!(find(text)?, "com.apple.TextEdit", "{text}");
        }
        assert!(find("/nowhere/None.app").is_err());
        assert!(find("com.example.none").is_err());
        Ok(())
    }
}
