//! Moves old screenshots out of the way.

use super::{Prefs, is_hidden, is_picture, is_screenshot, move_numbered};
use crate::options;
use anyhow::{Context, Result, bail};
use nitfix_core::{
    Feature, FeatureId, Host, Signal,
    settings::{Control, OptionSpec},
};
use nitfix_platform::{file_meta, log, paths};
use serde_json::Value;
use std::{
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime},
};

const TIMER: u64 = 1;
const FIRST: Duration = Duration::from_secs(3);
const EVERY: Duration = Duration::from_secs(30 * 60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const KEEP_TAG: &str = "Nitfix Ignore";

#[derive(Default)]
pub struct Archive {
    busy: Arc<AtomicBool>,
}

impl Archive {
    fn sweep(&self, saved: &Value) -> Result<()> {
        let Some(target) = options::folder(saved, "folder") else { return Ok(()) };
        let age = DAY.mul_f64(options::number(saved, "days", 30.0).clamp(0.0, 36_500.0));
        if self.busy.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        let busy = self.busy.clone();
        let started = std::thread::Builder::new().name("nitfix-archive".into()).spawn(move || {
            let prefs = Prefs::read();
            // A folder just for screenshots may hold pictures of a tool this app does not know.
            let shared = ["Desktop", "Downloads", "Documents", "Pictures", ""].map(|name| paths::home().join(name));
            let everything = !shared.contains(&prefs.folder);
            let chosen = |path: &Path| everything || is_screenshot(path, prefs.name.as_deref());
            match sweep(&prefs.folder, &target, SystemTime::now(), age, chosen, file_meta::date_added) {
                Ok(0) => {}
                Ok(count) => log::info(format_args!("archived {count} screenshots")),
                Err(error) => log::error(format_args!("archiving screenshots failed: {error:#}")),
            }
            busy.store(false, Ordering::Release);
        });
        if let Err(error) = started {
            self.busy.store(false, Ordering::Release);
            return Err(error.into());
        }
        Ok(())
    }
}

impl Feature for Archive {
    fn id(&self) -> FeatureId {
        FeatureId::ScreenshotArchive
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        host.wake_after(self.id(), FIRST, TIMER);
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        match signal {
            Signal::Timer { token: TIMER } => host.wake_after(self.id(), EVERY, TIMER),
            Signal::DidWake => {}
            _ => return Ok(()),
        }
        self.sweep(&host.options(self.id()))
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![
            options::spec("folder", "Archive folder", Control::Folder),
            options::spec(
                "days",
                "Archive after",
                Control::Number { default: 30.0, min: 1.0, max: 3650.0, step: 1.0, unit: "days".into() },
            ),
        ]
    }
}

/// Moves what is old enough and returns how many files moved. One file that cannot move does not
/// stop the others.
fn sweep(
    source: &Path,
    target: &Path,
    now: SystemTime,
    age: Duration,
    chosen: impl Fn(&Path) -> bool,
    added: impl Fn(&Path) -> Option<SystemTime>,
) -> Result<usize> {
    // A missing folder can be a disk that is not connected, so it is not created again.
    let real = target.canonicalize().context("The archive folder is not available")?;
    if real == source.canonicalize().context("The screenshot folder is not available")? {
        bail!("Choose an archive folder that is not the screenshot folder");
    }
    let mut moved = 0;
    let mut failed = None;
    for entry in fs::read_dir(source)?.flatten() {
        let path = entry.path();
        if !entry.file_type().is_ok_and(|kind| kind.is_file()) || is_hidden(&path) || !is_picture(&path) {
            continue;
        }
        let old = added(&path).and_then(|added| now.duration_since(added).ok()).is_some_and(|past| past >= age);
        if !old || !chosen(&path) || file_meta::tags(&path).iter().any(|tag| tag == KEEP_TAG) {
            continue;
        }
        let part = |part: Option<&std::ffi::OsStr>| part.and_then(|text| text.to_str()).map(str::to_owned);
        let (Some(stem), Some(ending)) = (part(path.file_stem()), part(path.extension())) else { continue };
        match move_numbered(&path, &real, &stem, " ", &ending) {
            Ok(_) => moved += 1,
            Err(error) => failed = Some(error.context(format!("{} stays", path.display()))),
        }
    }
    match failed {
        Some(error) if moved == 0 => Err(error),
        Some(error) => {
            log::error(format_args!("{error:#}"));
            Ok(moved)
        }
        None => Ok(moved),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        os::unix::fs::{PermissionsExt, symlink},
        path::PathBuf,
    };

    struct Folders(PathBuf);

    impl Folders {
        fn new(name: &str) -> Result<Self> {
            let dir = std::env::temp_dir().canonicalize()?.join(format!("nitfix-{name}-{}", std::process::id()));
            fs::create_dir_all(dir.join("shots"))?;
            fs::create_dir_all(dir.join("archive"))?;
            Ok(Self(dir))
        }

        fn sweep(&self) -> Result<usize> {
            let old = |path: &Path| {
                let name = path.file_name()?.to_str()?;
                Some(SystemTime::now() - if name.starts_with("new") { DAY } else { 40 * DAY })
            };
            sweep(&self.0.join("shots"), &self.0.join("archive"), SystemTime::now(), 30 * DAY, |_| true, old)
        }

        fn has(&self, path: &str) -> bool {
            self.0.join(path).symlink_metadata().is_ok()
        }
    }

    impl Drop for Folders {
        fn drop(&mut self) {
            let _ = fs::set_permissions(self.0.join("archive"), fs::Permissions::from_mode(0o755));
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_old_pictures_move_and_names_never_clash() -> Result<()> {
        let folders = Folders::new("archive")?;
        let file = |path: &str, text: &str| fs::write(folders.0.join(path), text);
        file("shots/old.png", "second")?;
        file("archive/old.png", "first")?;
        file("shots/new.png", "new")?;
        file("shots/notes.txt", "notes")?;
        file("shots/.old.png", "draft")?;
        fs::create_dir(folders.0.join("shots/package.png"))?;
        symlink("old.png", folders.0.join("shots/link.png"))?;
        assert_eq!(folders.sweep()?, 1);
        assert_eq!(fs::read_to_string(folders.0.join("archive/old.png"))?, "first");
        assert_eq!(fs::read_to_string(folders.0.join("archive/old 2.png"))?, "second");
        for kept in ["shots/new.png", "shots/notes.txt", "shots/.old.png", "shots/package.png", "shots/link.png"] {
            assert!(folders.has(kept), "{kept}");
        }
        Ok(())
    }

    #[test]
    fn a_failed_move_keeps_the_original() -> Result<()> {
        let folders = Folders::new("archive-locked")?;
        fs::write(folders.0.join("shots/old.png"), "keep")?;
        fs::set_permissions(folders.0.join("archive"), fs::Permissions::from_mode(0o555))?;
        assert!(folders.sweep().is_err());
        assert!(folders.has("shots/old.png"));
        Ok(())
    }

    #[test]
    fn the_same_or_a_missing_folder_is_refused() -> Result<()> {
        let folders = Folders::new("archive-same")?;
        fs::write(folders.0.join("shots/old.png"), "keep")?;
        symlink("shots", folders.0.join("alias"))?;
        for target in ["alias", "gone"] {
            let done = sweep(
                &folders.0.join("shots"),
                &folders.0.join(target),
                SystemTime::now(),
                DAY,
                |_| true,
                |_| Some(SystemTime::UNIX_EPOCH),
            );
            assert!(done.is_err());
        }
        assert!(folders.has("shots/old.png"));
        assert!(!folders.has("gone"));
        Ok(())
    }
}
