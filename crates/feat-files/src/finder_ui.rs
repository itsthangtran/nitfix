//! What needs Finder's own window: selecting, renaming, windows and hidden files.

use anyhow::{Context, Result, bail};
use nitfix_core::{Key, Mods, Synth};
use nitfix_platform::{apps, ax, finder, paths, process::osascript, synth};
use std::{
    collections::HashSet,
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

const FINDER: &str = "com.apple.finder";
const TIMEOUT: Duration = Duration::from_secs(30);
const RETURN: Key = Key(36);
const PERIOD: Key = Key(47);

/// Reads the arguments as files before talking to Finder, which has its own idea of paths.
const FILES: &str = "on run argv
set targets to {}
repeat with one in argv
set end of targets to (POSIX file (contents of one)) as alias
end repeat
";

fn script(body: &str, items: &[PathBuf]) -> Result<String> {
    let items = items
        .iter()
        .map(|path| path.to_str().context("This path cannot be sent to Finder"))
        .collect::<Result<Vec<_>>>()?;
    Ok(osascript(&format!("{FILES}tell application \"Finder\"\n{body}\nend tell\nend run"), &items, TIMEOUT)?)
}

fn until(limit: Duration, mut test: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + limit;
    loop {
        if test() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn in_front() -> bool {
    apps::frontmost().is_some_and(|app| app.bundle == FINDER)
}

fn bring_forward() -> Result<()> {
    if in_front() {
        return Ok(());
    }
    script("activate", &[])?;
    if until(Duration::from_secs(3), in_front) { Ok(()) } else { bail!("Finder did not come forward") }
}

/// Selects items in a window that shows their folder, or on the desktop.
pub fn select(items: &[PathBuf]) -> Result<()> {
    let desktop = paths::home().join("Desktop");
    if items.iter().all(|item| item.parent() == Some(&desktop)) {
        script("activate\nselect targets", items)?;
        return Ok(());
    }
    finder::reveal(items)
}

fn is_selected(item: &Path) -> bool {
    let Ok(selection) = finder::selection() else { return false };
    let [selected] = &selection[..] else { return false };
    let id = |path: &Path| fs::symlink_metadata(path).map(|metadata| (metadata.dev(), metadata.ino())).ok();
    id(selected).is_some() && id(selected) == id(item)
}

/// Whether a name is being typed in Finder.
fn is_editing() -> bool {
    let Some(finder) = apps::find(FINDER).into_iter().next() else { return false };
    let focused = ax::Element::app(finder.pid).element("AXFocusedUIElement");
    focused
        .and_then(|element| element.string("AXRole"))
        .is_ok_and(|role| matches!(role.as_str(), "AXTextField" | "AXTextArea"))
}

/// Selects a new item and opens its name for editing.
pub fn rename(item: &Path) -> Result<()> {
    select(&[item.to_owned()])?;
    if !until(Duration::from_secs(5), || is_selected(item)) {
        bail!("{} was created, but Finder did not select it", crate::tool::name(item));
    }
    bring_forward()?;
    for _ in 0..3 {
        if is_editing() {
            return Ok(());
        }
        synth::post(&[Synth::KeyTap { key: RETURN, mods: Mods::default() }]);
        if until(Duration::from_millis(1000), is_editing) {
            return Ok(());
        }
    }
    bail!("{} was created, but Finder did not start renaming it", crate::tool::name(item))
}

/// Waits until the user has typed the name, then says where the item is now.
pub fn named(item: &Path, id: (u64, u64)) -> Option<PathBuf> {
    until(Duration::from_secs(600), || !is_editing());
    // Finder renames shortly after the field closes.
    thread::sleep(Duration::from_millis(300));
    find(item.parent()?, id)
}

pub fn file_id(item: &Path) -> Result<(u64, u64)> {
    let metadata = fs::symlink_metadata(item)?;
    Ok((metadata.dev(), metadata.ino()))
}

fn find(dir: &Path, id: (u64, u64)) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| file_id(path).is_ok_and(|other| other == id))
}

pub fn open_windows(folders: &[PathBuf]) -> Result<()> {
    script("activate\nrepeat with one in targets\nmake new Finder window to one\nend repeat", folders).map(|_| ())
}

/// Shows a folder in the window in use.
pub fn go_to(folder: &Path) -> Result<()> {
    let body = "activate\nif (count of Finder windows) is 0 then\nmake new Finder window to item 1 of targets\nelse\n\
        set target of front Finder window to item 1 of targets\nend if";
    script(body, &[folder.to_owned()]).map(|_| ())
}

/// Presses Shift+Command+Period, Finder's own switch. It lasts until Finder restarts.
pub fn toggle_hidden() -> Result<()> {
    bring_forward()?;
    let app = apps::find(FINDER).into_iter().next().context("Finder is not running")?;
    // The question of Shortcuts keeps the keyboard while an action runs.
    let mods = Mods { command: true, shift: true, ..Mods::default() };
    synth::post_to(app.pid, &[Synth::KeyTap { key: PERIOD, mods }]);
    Ok(())
}

/// Items Finder shows in a folder.
fn shown(folder: &Path) -> Result<Vec<PathBuf>> {
    let body = "set links to URL of every item of folder (item 1 of targets)\n\
        set AppleScript's text item delimiters to linefeed\nreturn links as text";
    Ok(script(body, &[folder.to_owned()])?.lines().filter_map(from_url).collect())
}

fn from_url(url: &str) -> Option<PathBuf> {
    let text = url.strip_prefix("file://")?.trim_end_matches('/');
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((first, tail)) = rest.split_first() {
        let code = tail
            .get(..2)
            .filter(|_| *first == b'%')
            .and_then(|digits| u8::from_str_radix(str::from_utf8(digits).ok()?, 16).ok());
        bytes.push(code.unwrap_or(*first));
        rest = if code.is_some() { &tail[2..] } else { tail };
    }
    String::from_utf8(bytes).ok().map(PathBuf::from)
}

/// Compares files and not names, since Finder may spell an accent differently.
fn rest_of(all: Vec<PathBuf>, picked: &[PathBuf]) -> Vec<PathBuf> {
    let picked: HashSet<_> = picked.iter().filter_map(|path| file_id(path).ok()).collect();
    all.into_iter().filter(|path| file_id(path).is_ok_and(|id| !picked.contains(&id))).collect()
}

pub fn invert(folder: &Path, picked: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let rest = rest_of(shown(folder)?, picked);
    if rest.is_empty() {
        script("set selection to {}", &[])?;
    } else {
        select(&rest)?;
    }
    Ok(rest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::Scratch;

    #[test]
    fn finder_urls_become_paths() {
        assert_eq!(from_url("file:///tmp/a%20b/caf%C3%A9/"), Some(PathBuf::from("/tmp/a b/café")));
        assert_eq!(from_url("file:///100%25%"), Some(PathBuf::from("/100%%")));
        assert_eq!(from_url("https://example.com"), None);
    }

    #[test]
    fn inverting_keeps_the_order_of_the_rest() {
        let scratch = Scratch::new();
        let all = ["a", "cafe\u{301}", "c"].map(|name| scratch.file(name, "")).to_vec();
        let composed = scratch.0.join("caf\u{e9}");
        assert_eq!(rest_of(all.clone(), &[composed]), [all[0].clone(), all[2].clone()]);
        assert!(rest_of(all.clone(), &all).is_empty());
    }

    #[test]
    fn a_renamed_file_is_found_again() -> Result<()> {
        let scratch = Scratch::new();
        let file = scratch.file("Untitled.txt", "");
        let id = file_id(&file)?;
        let renamed = scratch.0.join("Notes.txt");
        fs::rename(&file, &renamed)?;
        assert_eq!(find(&scratch.0, id), Some(renamed));
        Ok(())
    }
}
