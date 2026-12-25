//! Tells finished downloads from files that are still being written.

use nitfix_core::{FeatureId, Host};
use nitfix_platform::paths;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

/// Names browsers and download tools use until a file is complete.
const PARTIAL: [&str; 8] = ["download", "crdownload", "part", "partial", "opdownload", "aria2", "tmp", "icloud"];
const TICK: Duration = Duration::from_millis(400);
/// Timer token shared by the features here; each has its own timers.
const TOKEN: u64 = 1;

pub fn local_downloads() -> PathBuf {
    paths::home().join("Downloads")
}

pub fn cloud_downloads() -> PathBuf {
    paths::home().join("Library/Mobile Documents/com~apple~CloudDocs/Downloads")
}

pub fn is_partial(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    name.starts_with('.')
        || PARTIAL.iter().any(|extension| name.strip_suffix(extension).is_some_and(|stem| stem.ends_with('.')))
}

/// Firefox and others keep an unfinished file beside the final name.
fn has_partial_beside(path: &Path) -> bool {
    PARTIAL.iter().any(|extension| {
        let mut beside = path.as_os_str().to_owned();
        beside.push(".");
        beside.push(extension);
        fs::symlink_metadata(beside).is_ok()
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    Gone,
    /// Known to be unfinished.
    Busy,
    Still {
        size: u64,
        modified: Option<SystemTime>,
    },
}

pub fn read(path: &Path) -> Reading {
    match fs::symlink_metadata(path) {
        Err(_) => Reading::Gone,
        Ok(_) if has_partial_beside(path) => Reading::Busy,
        Ok(metadata) => Reading::Still { size: metadata.len(), modified: metadata.modified().ok() },
    }
}

/// Files that must look the same twice in a row before anything touches them.
#[derive(Debug, Default)]
pub struct Settling {
    waiting: BTreeMap<PathBuf, Option<Reading>>,
}

impl Settling {
    pub fn note(&mut self, path: PathBuf) {
        self.waiting.entry(path).or_default();
    }

    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// Returns the files that are finished and forgets them.
    pub fn step(&mut self, read: impl Fn(&Path) -> Reading) -> Vec<PathBuf> {
        let mut ready = Vec::new();
        self.waiting.retain(|path, last| {
            let now = read(path);
            if now == Reading::Gone {
                return false;
            }
            if now != Reading::Busy && *last == Some(now) {
                ready.push(path.clone());
                return false;
            }
            *last = Some(now);
            true
        });
        ready
    }

    /// Looks again soon while something waits.
    pub fn schedule(&self, id: FeatureId, host: &dyn Host) {
        if !self.is_empty() {
            host.wake_after(id, TICK, TOKEN);
        }
    }

    pub fn is_tick(token: u64) -> bool {
        token == TOKEN
    }
}

/// The item directly in one of the folders that a change belongs to.
pub fn top_item(dirs: &[PathBuf], path: &Path) -> Option<PathBuf> {
    dirs.iter().find_map(|dir| Some(dir.join(path.strip_prefix(dir).ok()?.components().next()?)))
}

pub fn items(dir: &Path) -> Vec<PathBuf> {
    let mut all: Vec<_> = fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
    all.sort();
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::Scratch;

    #[test]
    fn a_file_is_ready_once_it_stops_changing() {
        let still = |size| Reading::Still { size, modified: None };
        let mut settling = Settling::default();
        settling.note("/a".into());
        for reading in [still(1), still(2), Reading::Busy, Reading::Busy, still(2)] {
            assert!(settling.step(|_| reading).is_empty());
        }
        assert_eq!(settling.step(|_| still(2)), [PathBuf::from("/a")]);
        assert!(settling.is_empty());
        settling.note("/b".into());
        assert!(settling.step(|_| Reading::Gone).is_empty());
        assert!(settling.is_empty());
    }

    #[test]
    fn unfinished_downloads_are_recognized() {
        for name in ["a.ics.download", "a.CRDOWNLOAD", "a.part", ".hidden", ".a.ics.icloud"] {
            assert!(is_partial(Path::new(name)), "{name}");
        }
        assert!(!is_partial(Path::new("part")));
        assert!(!is_partial(Path::new("spare.parts")));
        let scratch = Scratch::new();
        let file = scratch.file("a.ics", "");
        assert!(matches!(read(&file), Reading::Still { size: 0, .. }));
        scratch.file("a.ics.part", "x");
        assert_eq!(read(&file), Reading::Busy);
    }

    #[test]
    fn changes_deep_inside_belong_to_the_top_item() {
        let dirs = [PathBuf::from("/d")];
        assert_eq!(top_item(&dirs, Path::new("/d/a/b/c")), Some("/d/a".into()));
        assert_eq!(top_item(&dirs, Path::new("/d")), None);
        assert_eq!(top_item(&dirs, Path::new("/other/a")), None);
    }
}
