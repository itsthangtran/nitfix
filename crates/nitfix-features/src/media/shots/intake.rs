//! Notices each new screenshot once.

use super::Prefs;
use anyhow::Result;
use nitfix_platform::{log, signals, spotlight_meta};
use std::{
    collections::HashSet,
    ffi::OsStr,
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
const PICTURES: [&str; 9] = ["png", "jpg", "jpeg", "heic", "heif", "tiff", "tif", "gif", "webp"];

/// Device and inode, which a rename keeps.
type FileKey = (u64, u64);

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
    /// later change gives it another chance.
    pub fn start(mut handle: impl FnMut(&Path) -> bool + Send + 'static) -> Result<Self> {
        let (tx, rx) = mpsc::channel();
        let alive = Arc::new(AtomicBool::new(true));
        let (changes, running) = (tx.clone(), alive.clone());
        std::thread::Builder::new().name("nitfix-screenshots".into()).spawn(move || {
            let mut known = Known { since: SystemTime::now(), ..Known::default() };
            let mut prefs = Prefs::read();
            let mut watched = follow(&prefs.folder, &changes);
            let mut checked = SystemTime::now();
            while running.load(Ordering::Acquire) {
                if checked.elapsed().map_or(true, |age| age >= SETTINGS_CHECK) {
                    checked = SystemTime::now();
                    prefs = Prefs::read();
                    if watched.as_ref().is_none_or(|(old, _)| *old != prefs.folder || !old.is_dir()) {
                        watched = follow(&prefs.folder, &changes);
                    }
                }
                let (path, arrived) = match rx.recv_timeout(SETTINGS_CHECK) {
                    Ok(News::Changed(path, arrived)) => (path, arrived),
                    Err(RecvTimeoutError::Timeout) => continue,
                    Ok(News::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                };
                let inside = watched.as_ref().is_some_and(|(folder, _)| path.parent() == Some(folder));
                if let Some(key) = inside.then(|| known.meet(&path, arrived, prefs.name.as_deref())).flatten()
                    && !(settled(&path) && handle(&path))
                {
                    known.forget(key, &path);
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

/// Whether macOS marked a picture as its screenshot, or it is named the way the user's setting
/// names them. One that came from another Mac does not count.
fn is_screenshot(path: &Path, own_name: Option<&str>) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let ending = path.extension().and_then(OsStr::to_str).unwrap_or_default();
    !name.starts_with('.')
        && PICTURES.iter().any(|known| known.eq_ignore_ascii_case(ending))
        && !spotlight_meta::is_download(path)
        && (spotlight_meta::is_capture(path) || own_name.is_some_and(|own| name.starts_with(own)))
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
    fn meet(&mut self, path: &Path, arrived: SystemTime, own_name: Option<&str>) -> Option<FileKey> {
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
        if !meta.is_file() || !fresh || self.paths.contains(path) || !is_screenshot(path, own_name) {
            return None;
        }
        self.files.insert(key);
        self.paths.insert(path.to_owned());
        Some(key)
    }

    fn forget(&mut self, key: FileKey, path: &Path) {
        self.files.remove(&key);
        self.paths.remove(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAME: Option<&str> = Some("Shot");

    #[test]
    fn a_shot_is_met_once_through_renames_and_edits() -> Result<()> {
        let dir = std::env::temp_dir().canonicalize()?.join(format!("nitfix-intake-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let mut known = Known::default();
        let mut meet = |name: &str| known.meet(&dir.join(name), SystemTime::now(), NAME).is_some();
        fs::write(dir.join(".Shot a.png"), "a")?;
        assert!(!meet(".Shot a.png"));
        fs::rename(dir.join(".Shot a.png"), dir.join("Shot a.png"))?;
        assert!(meet("Shot a.png"));
        assert!(!meet("Shot a.png"));
        fs::rename(dir.join("Shot a.png"), dir.join("Shot b.png"))?;
        assert!(!meet("Shot a.png"));
        assert!(!meet("Shot b.png"));
        // An editor saves by putting a new file in place of the old one.
        fs::write(dir.join("draft"), "edited")?;
        fs::rename(dir.join("draft"), dir.join("Shot b.png"))?;
        assert!(!meet("Shot b.png"));
        // The name is free again after the user deletes the file.
        fs::remove_file(dir.join("Shot b.png"))?;
        assert!(!meet("Shot b.png"));
        fs::write(dir.join("Shot b.png"), "next")?;
        assert!(meet("Shot b.png"));
        fs::create_dir(dir.join("Shot c.png"))?;
        std::os::unix::fs::symlink("Shot b.png", dir.join("Shot d.png"))?;
        fs::write(dir.join("Shot e.txt"), "text")?;
        fs::write(dir.join("photo.png"), "other")?;
        for other in ["Shot c.png", "Shot d.png", "Shot e.txt", "photo.png"] {
            assert!(!meet(other), "{other}");
        }
        fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn old_files_are_left_alone() -> Result<()> {
        let dir = std::env::temp_dir().canonicalize()?.join(format!("nitfix-intake-old-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let path = dir.join("Shot old.png");
        fs::write(&path, "old")?;
        let later = SystemTime::now() + 2 * FRESH;
        assert!(Known::default().meet(&path, later, NAME).is_none());
        assert!(Known { since: later, ..Known::default() }.meet(&path, later, NAME).is_none());
        // A slow queue must not make a new file old.
        assert!(Known::default().meet(&path, SystemTime::now(), NAME).is_some());
        fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
