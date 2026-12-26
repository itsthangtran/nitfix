//! Opens files and folders in the code editors on this Mac, or in the apps the user chose.

use crate::finder::{
    in_background,
    menu::{self, Item, entry, is_folder, targets},
};
use anyhow::{Context, Result};
use nitfix_core::{
    FeatureId, Invocation,
    ipc::MenuEntry,
    settings::{Control, OptionSpec},
};
use nitfix_platform::apps;
use serde_json::{Value, json};
use std::{
    cell::LazyCell,
    collections::BTreeSet,
    fs::{self, File},
    io::Read,
    os::macos::fs::MetadataExt,
    path::{Path, PathBuf},
};

pub const ITEM: Item = Item {
    id: FeatureId::FinderMenuOpenInApp,
    entries,
    run,
    options: || {
        let label = "Apps (code editors on this Mac when empty)".into();
        vec![OptionSpec { key: "apps".into(), label, control: Control::AppList }]
    },
};

const CODE_EDITORS: [&str; 28] = [
    "com.microsoft.VSCode",
    "com.microsoft.VSCodeInsiders",
    "com.vscodium",
    "com.todesktop.230313mzl4w4u92",
    "com.exafunction.windsurf",
    "dev.zed.Zed",
    "com.sublimetext.4",
    "com.sublimetext.3",
    "com.panic.Nova",
    "com.barebones.bbedit",
    "com.macromates.TextMate",
    "com.coteditor.CotEditor",
    "com.github.atom",
    "com.jetbrains.intellij",
    "com.jetbrains.intellij.ce",
    "com.jetbrains.WebStorm",
    "com.jetbrains.pycharm",
    "com.jetbrains.pycharm.ce",
    "com.jetbrains.PhpStorm",
    "com.jetbrains.rubymine",
    "com.jetbrains.goland",
    "com.jetbrains.CLion",
    "com.jetbrains.rustrover",
    "com.jetbrains.fleet",
    "org.vim.MacVim",
    "com.neovide.neovide",
    "org.gnu.Emacs",
    "com.apple.dt.Xcode",
];
/// The menu must open at once, so only the first items of a large selection are looked at.
const TEXT_LOOKS: usize = 20;
const TYPE_LOOKS: usize = 200;
const TYPES: usize = 10;
/// Reading a file that is only in the cloud would download it.
const DATALESS: u32 = 0x4000_0000;

fn wanted(options: &Value) -> Vec<&str> {
    let saved = options.get("apps").and_then(Value::as_array).filter(|apps| !apps.is_empty());
    saved.map_or_else(|| CODE_EDITORS.to_vec(), |apps| apps.iter().filter_map(Value::as_str).collect())
}

fn entries(invocation: &Invocation, options: &Value) -> Vec<MenuEntry> {
    let targets = targets(invocation);
    if targets.is_empty() {
        return Vec::new();
    }
    let editable =
        LazyCell::new(|| invocation.paths.iter().take(TEXT_LOOKS).all(|path| is_folder(path) || is_text(path)));
    let handlers = LazyCell::new(|| handlers(targets));
    wanted(options)
        .into_iter()
        .filter_map(|bundle| Some((bundle, apps::locate(bundle)?)))
        .filter(|(bundle, app)| {
            (CODE_EDITORS.contains(bundle) && *editable) || handlers.iter().all(|apps| apps.contains(app))
        })
        .map(|(bundle, app)| {
            let title = format!("Open in {}", app.file_stem().unwrap_or_default().to_string_lossy());
            let row = entry(FeatureId::FinderMenuOpenInApp, title, "arrow.up.forward.app");
            MenuEntry { arg: json!({ "app": bundle }), ..row }
        })
        .collect()
}

/// The apps for each type of file. One file of a type answers for the rest.
fn handlers(targets: &[PathBuf]) -> Vec<Vec<PathBuf>> {
    let mut seen = BTreeSet::new();
    let samples =
        targets.iter().take(TYPE_LOOKS).filter(|path| seen.insert((path.is_dir(), path.extension()))).take(TYPES);
    samples.map(|path| apps::handlers_for_file(path)).collect()
}

/// Whether the file reads as plain text.
fn is_text(path: &Path) -> bool {
    let local = fs::metadata(path).is_ok_and(|data| data.is_file() && data.st_flags() & DATALESS == 0);
    let mut head = [0; 4096];
    local
        && File::open(path)
            .and_then(|mut file| file.read(&mut head))
            .is_ok_and(|length| looks_like_text(&head[..length]))
}

fn looks_like_text(head: &[u8]) -> bool {
    if head.starts_with(b"%PDF") || head.starts_with(b"{\\rtf") {
        return false;
    }
    if head.starts_with(&[0xFF, 0xFE]) || head.starts_with(&[0xFE, 0xFF]) {
        return true;
    }
    // Old text files use other encodings, but text never holds these control characters.
    !head.iter().any(|byte| matches!(byte, 0..=8 | 14..=26 | 28..=31))
}

fn run(invocation: &Invocation) -> Result<()> {
    let app = invocation.args.get("app").and_then(Value::as_str).context("Choose an app from the menu")?.to_owned();
    let targets = menu::chosen(invocation)?.to_vec();
    in_background(FeatureId::FinderMenuOpenInApp, move || apps::open_paths(&targets, Some(&app)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finder::tests::Scratch;

    #[test]
    fn code_editors_are_offered_until_apps_are_chosen() {
        assert_eq!(wanted(&Value::Null), CODE_EDITORS);
        assert_eq!(wanted(&json!({"apps": []})), CODE_EDITORS);
        assert_eq!(wanted(&json!({"apps": ["com.apple.TextEdit"]})), ["com.apple.TextEdit"]);
    }

    #[test]
    fn text_is_told_from_binary_data() {
        for text in ["naïve\ttext\r\n".as_bytes(), b"caf\xe9", b"", b"\xff\xfea\0"] {
            assert!(looks_like_text(text), "{text:?}");
        }
        for binary in [&b"PK\x03\x04"[..], b"%PDF-1.7", b"{\\rtf1", b"\x89PNG\r\n\x1a\n"] {
            assert!(!looks_like_text(binary), "{binary:?}");
        }
    }

    #[test]
    fn only_files_count_as_text_and_links_are_followed() {
        let dir = Scratch::new();
        let (file, link) = (dir.0.join("Makefile"), dir.0.join("link"));
        fs::write(&file, "all:\n").unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert!(is_text(&file) && is_text(&link));
        assert!(!is_text(&dir.0) && !is_text(&dir.0.join("missing")));
    }
}
