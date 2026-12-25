//! Notices each new screenshot once, whatever tool saved it.

use super::{Prefs, is_hidden, is_picture};
use anyhow::Result;
use nitfix_platform::{apps, file_meta, log, signals, spotlight_meta};
use std::{
    collections::HashSet,
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError, Sender},
    },
    time::{Duration, SystemTime},
};

const SETTINGS_CHECK: Duration = Duration::from_secs(3);
/// A file that is older when it shows up was moved or copied here.
const FRESH: Duration = Duration::from_secs(60);
const CLEAN_SHOT: [&str; 2] = ["pl.maketheweb.cleanshotx", "pl.maketheweb.cleanshotx-setapp"];

/// Device and inode, which a rename keeps.
pub type FileKey = (u64, u64);

#[derive(Clone, Debug)]
pub struct Shot {
    pub path: PathBuf,
    pub key: FileKey,
    pub created: SystemTime,
}

pub fn key(path: &Path) -> Option<FileKey> {
    fs::symlink_metadata(path).ok().map(|meta| (meta.dev(), meta.ino()))
}

enum News {
    Changed(PathBuf, SystemTime),
    Stop,
}

/// Follows the screenshot folder until dropped.
pub struct Intake {
    tx: Sender<News>,
    alive: Arc<AtomicBool>,
}

impl Drop for Intake {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Release);
        let _ = self.tx.send(News::Stop);
    }
}

impl Intake {
    /// `handle` runs on a worker thread. It returns false when the file could not be read, so a
    /// later change gives it another chance. The flag turns false when the feature stops.
    pub fn start(mut handle: impl FnMut(&Shot, &AtomicBool) -> bool + Send + 'static) -> Result<Self> {
        let (tx, rx) = mpsc::channel();
        let alive = Arc::new(AtomicBool::new(true));
        let (changes, running) = (tx.clone(), alive.clone());
        std::thread::Builder::new().name("nitfix-screenshots".into()).spawn(move || {
            let mut known = Known { since: SystemTime::now(), ..Known::default() };
            let mut watched: Option<(PathBuf, signals::FolderWatch)> = None;
            let mut checked = SystemTime::UNIX_EPOCH;
            while running.load(Ordering::Acquire) {
                if checked.elapsed().map_or(true, |age| age >= SETTINGS_CHECK) {
                    checked = SystemTime::now();
                    let folder = Prefs::read().folder;
                    if watched.as_ref().is_none_or(|(old, _)| *old != folder || !old.is_dir()) {
                        watched = follow(&folder, &changes);
                    }
                }
                let (path, arrived) = match rx.recv_timeout(SETTINGS_CHECK) {
                    Ok(News::Changed(path, arrived)) => (path, arrived),
                    Err(RecvTimeoutError::Timeout) => continue,
                    Ok(News::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                };
                let inside = watched.as_ref().is_some_and(|(folder, _)| path.parent() == Some(folder));
                if let Some(shot) = inside.then(|| known.meet(&path, arrived)).flatten()
                    && !(settled(&shot.path) && handle(&shot, &running))
                {
                    known.forget(&shot);
                }
            }
        })?;
        Ok(Self { tx, alive })
    }
}

/// Watches a folder and reports what is already inside, because the settings are read a little
/// after they change.
fn follow(folder: &Path, changes: &Sender<News>) -> Option<(PathBuf, signals::FolderWatch)> {
    let sink = changes.clone();
    let watch = signals::watch_folder(folder, move |path| {
        let _ = sink.send(News::Changed(path, SystemTime::now()));
    });
    let watch = watch.inspect_err(|error| log::error(format_args!("screenshot folder: {error:#}"))).ok()?;
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let _ = changes.send(News::Changed(entry.path(), SystemTime::now()));
    }
    Some((folder.to_owned(), watch))
}

/// Waits until the tool has finished writing.
fn settled(path: &Path) -> bool {
    let size = || fs::metadata(path).ok().map(|meta| meta.len());
    let mut last = size();
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(100));
        let now = size();
        if now.is_none() || (now == last && now > Some(0)) {
            return now.is_some();
        }
        last = now;
    }
    false
}

struct Known {
    since: SystemTime,
    files: HashSet<FileKey>,
    paths: HashSet<PathBuf>,
}

impl Default for Known {
    fn default() -> Self {
        Self { since: SystemTime::UNIX_EPOCH, files: HashSet::new(), paths: HashSet::new() }
    }
}

impl Known {
    fn meet(&mut self, path: &Path, arrived: SystemTime) -> Option<Shot> {
        if is_hidden(path) || !is_picture(path) {
            return None;
        }
        let Ok(meta) = fs::symlink_metadata(path) else {
            self.paths.remove(path);
            return None;
        };
        let key = (meta.dev(), meta.ino());
        if self.files.contains(&key) {
            // Renamed. An edit that replaces the file later keeps this path.
            self.paths.insert(path.to_owned());
            return None;
        }
        let created = meta.created().ok()?;
        let fresh = created >= self.since && arrived.duration_since(created).unwrap_or_default() < FRESH;
        if !meta.is_file() || !fresh || self.paths.contains(path) || !Marks::read(path).is_screenshot() {
            return None;
        }
        self.files.insert(key);
        self.paths.insert(path.to_owned());
        Some(Shot { path: path.to_owned(), key, created })
    }

    fn forget(&mut self, shot: &Shot) {
        self.files.remove(&shot.key);
        self.paths.remove(&shot.path);
    }
}

/// What tells a new picture from a screenshot.
#[derive(Clone, Copy, Debug, Default)]
struct Marks {
    /// Written by the system tool.
    capture: bool,
    download: bool,
    /// The name starts the way CleanShot or the user's own setting starts it.
    name: bool,
    clean_shot_wrote: bool,
    clean_shot_runs: bool,
}

impl Marks {
    fn read(path: &Path) -> Self {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let quarantine = file_meta::xattr(path, "com.apple.quarantine");
        Self {
            capture: spotlight_meta::is_capture(path),
            download: spotlight_meta::is_download(path),
            name: name.starts_with("CleanShot") || Prefs::read().name.is_some_and(|own| name.starts_with(&own)),
            clean_shot_wrote: quarantine.is_some_and(|mark| String::from_utf8_lossy(&mark).contains("CleanShot")),
            clean_shot_runs: CLEAN_SHOT.iter().any(|app| !apps::find(app).is_empty()),
        }
    }

    fn is_screenshot(self) -> bool {
        // CleanShot can use any file name, so while it runs every new picture made on this Mac counts.
        !self.download && (self.capture || self.name || self.clean_shot_wrote || self.clean_shot_runs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downloads_and_other_pictures_are_not_screenshots() {
        assert!(!Marks::default().is_screenshot());
        assert!(Marks { capture: true, ..Marks::default() }.is_screenshot());
        assert!(Marks { clean_shot_runs: true, ..Marks::default() }.is_screenshot());
        assert!(!Marks { clean_shot_runs: true, download: true, ..Marks::default() }.is_screenshot());
    }

    #[test]
    fn a_shot_is_met_once_through_renames_and_edits() -> Result<()> {
        let dir = std::env::temp_dir().canonicalize()?.join(format!("nitfix-intake-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let mut known = Known::default();
        let mut meet = |name: &str| known.meet(&dir.join(name), SystemTime::now()).is_some();
        fs::write(dir.join(".CleanShot a.png"), "a")?;
        assert!(!meet(".CleanShot a.png"));
        fs::rename(dir.join(".CleanShot a.png"), dir.join("CleanShot a.png"))?;
        assert!(meet("CleanShot a.png"));
        assert!(!meet("CleanShot a.png"));
        fs::rename(dir.join("CleanShot a.png"), dir.join("CleanShot b.png"))?;
        assert!(!meet("CleanShot a.png"));
        assert!(!meet("CleanShot b.png"));
        // An editor saves by putting a new file in place of the old one.
        fs::write(dir.join("draft"), "edited")?;
        fs::rename(dir.join("draft"), dir.join("CleanShot b.png"))?;
        assert!(!meet("CleanShot b.png"));
        // The name is free again after the user deletes the file.
        fs::remove_file(dir.join("CleanShot b.png"))?;
        assert!(!meet("CleanShot b.png"));
        fs::write(dir.join("CleanShot b.png"), "next")?;
        assert!(meet("CleanShot b.png"));
        fs::create_dir(dir.join("CleanShot c.png"))?;
        std::os::unix::fs::symlink("CleanShot b.png", dir.join("CleanShot d.png"))?;
        assert!(!meet("CleanShot c.png"));
        assert!(!meet("CleanShot d.png"));
        fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn old_files_are_left_alone() -> Result<()> {
        let dir = std::env::temp_dir().canonicalize()?.join(format!("nitfix-intake-old-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let path = dir.join("CleanShot old.png");
        fs::write(&path, "old")?;
        let later = SystemTime::now() + 2 * FRESH;
        assert!(Known::default().meet(&path, later).is_none());
        assert!(Known { since: later, ..Known::default() }.meet(&path, later).is_none());
        // A slow queue must not make a new file old.
        assert!(Known::default().meet(&path, SystemTime::now()).is_some());
        fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
