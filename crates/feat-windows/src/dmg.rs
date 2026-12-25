//! Installs apps from opened disk images and accepts their licenses.

use crate::{
    common::{Options, background, switch},
    desktop,
};
use anyhow::{Context, Result, bail};
use nitfix_core::{Feature, FeatureId, Host, Signal, settings::OptionSpec};
use nitfix_platform::{
    apps, disk_image, log,
    overlay::{self, Question},
    paths, process,
};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

pub struct InstallOffer;

#[derive(Clone, Copy)]
struct After {
    trash_image: bool,
    open_app: bool,
}

impl Feature for InstallOffer {
    fn id(&self) -> FeatureId {
        FeatureId::DmgInstallOffer
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        if let Signal::VolumeMounted { path } = signal {
            let options = Options::load(host, self.id());
            let after =
                After { trash_image: options.flag("trash-image", false), open_app: options.flag("open-app", true) };
            let volume = path.clone();
            background(self.id(), move || offer(&volume, after));
        }
        Ok(())
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![
            switch("open-app", "Open the app after installing", true),
            switch("trash-image", "Move the disk image to the Trash after installing", false),
        ]
    }
}

#[derive(Debug, PartialEq)]
enum Content {
    /// An app to copy.
    App(PathBuf),
    /// An installer that does its own work.
    Installer(PathBuf),
}

/// What a volume offers at its top level.
fn content(volume: &Path) -> Result<Option<Content>> {
    let mut found: Vec<PathBuf> = fs::read_dir(volume)?.filter_map(|entry| Some(entry.ok()?.path())).collect();
    found.sort();
    let has = |path: &Path, extensions: &[&str]| {
        path.extension().is_some_and(|own| extensions.iter().any(|extension| own.eq_ignore_ascii_case(extension)))
    };
    let stem = |path: &Path| path.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    found.retain(|path| {
        !path.file_name().is_some_and(|name| name.to_string_lossy().starts_with('.')) && !path.is_symlink()
    });
    let label = volume.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let mut apps: Vec<&PathBuf> = found.iter().filter(|path| has(path, &["app"]) && path.is_dir()).collect();
    apps.retain(|path| !stem(path).starts_with("uninstall"));
    // Tools may lie next to the app that the volume is named after.
    apps.sort_by_key(|path| !label.contains(&stem(path)));
    if let Some(app) = apps.first() {
        let app = (*app).clone();
        let installer = stem(&app).starts_with("install") || stem(&app).ends_with("installer");
        return Ok(Some(if installer { Content::Installer(app) } else { Content::App(app) }));
    }
    Ok(found.into_iter().find(|path| has(path, &["pkg", "mpkg"])).map(Content::Installer))
}

fn offer(volume: &Path, after: After) -> Result<()> {
    let Some(image) = disk_image::source(volume)? else { return Ok(()) };
    let Some(content) = content(volume)? else { return Ok(()) };
    let source = match &content {
        Content::App(path) | Content::Installer(path) => path,
    };
    let name = source.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let question = |title: String, text: &str, button: &str| Question {
        title,
        text: text.into(),
        buttons: vec![button.into(), "Not Now".into()],
        icon: Some(source.clone()),
    };
    let Content::App(app) = &content else {
        if overlay::ask(question(format!("Open {name}?"), "This disk image contains an installer.", "Open"))? == 0 {
            apps::open_paths(std::slice::from_ref(source), None)?;
        }
        return Ok(());
    };
    let text = if existing(app).is_some() {
        "The app replaces the installed version, which goes to the Trash. The disk image is ejected."
    } else {
        "The app is copied to your Applications folder. The disk image is ejected."
    };
    if overlay::ask(question(format!("Install {name}?"), text, "Install"))? != 0 {
        return Ok(());
    }
    let result = install_and_clean(app, volume, &image, after);
    if let Err(error) = &result {
        overlay::tell(&format!("{name} was not installed"), &format!("{error:#}"))?;
    }
    result
}

fn existing(app: &Path) -> Option<PathBuf> {
    let target = Path::new("/Applications").join(app.file_name()?);
    target.symlink_metadata().is_ok().then_some(target)
}

fn install_and_clean(app: &Path, volume: &Path, image: &Path, after: After) -> Result<()> {
    if let Some(old) = existing(app)
        && let Some(running) = apps::running().iter().find(|running| running.path.as_deref() == Some(&*old))
    {
        desktop::quit_and_wait(running, Duration::from_secs(60))?;
    }
    let installed = match install(app, Path::new("/Applications"), copy, disk_image::trash) {
        // Accounts without admin rights have their own folder.
        Err(error)
            if error
                .downcast_ref::<std::io::Error>()
                .is_some_and(|error| error.kind() == ErrorKind::PermissionDenied) =>
        {
            let own = paths::home().join("Applications");
            fs::create_dir_all(&own)?;
            install(app, &own, copy, disk_image::trash)?
        }
        result => result?,
    };
    // The app is in place, so problems from here on are only worth a note.
    match disk_image::eject(volume) {
        Ok(()) if after.trash_image => {
            if let Err(error) = disk_image::trash(image) {
                log::error(format_args!("the disk image stays: {error:#}"));
            }
        }
        Ok(()) => {}
        Err(error) => log::error(format_args!("{error:#}")),
    }
    if after.open_app { apps::open_paths(&[installed], None) } else { Ok(()) }
}

fn copy(from: &Path, to: &Path) -> Result<()> {
    process::run("/usr/bin/ditto", &[from, to], Duration::from_secs(1800)).map(drop)
}

/// Copies next to the target first, so a failed copy never touches the installed version.
fn install(
    app: &Path,
    folder: &Path,
    copy: impl Fn(&Path, &Path) -> Result<()>,
    trash: impl Fn(&Path) -> Result<PathBuf>,
) -> Result<PathBuf> {
    let name = app.file_name().context("The app has no name")?;
    let target = folder.join(name);
    let staging = folder.join(format!(".nitfix-install-{}", std::process::id()));
    match fs::create_dir(&staging) {
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            bail!("Another app is being installed. Try again in a moment.")
        }
        result => result?,
    }
    let draft = staging.join(name);
    let result = copy(app, &draft).and_then(|()| {
        let old = if target.symlink_metadata().is_ok() { Some(trash(&target)?) } else { None };
        if let Err(error) = fs::rename(&draft, &target) {
            if let Some(old) = old {
                fs::rename(&old, &target).with_context(|| format!("The previous version is at {}", old.display()))?;
            }
            return Err(error.into());
        }
        Ok(target)
    });
    if let Err(error) = fs::remove_dir_all(&staging) {
        log::error(format_args!("{} stays: {error}", staging.display()));
    }
    result
}

/// Presses Agree in the license window of disk images.
#[derive(Default)]
pub struct AcceptLicense {
    running: Option<Arc<AtomicBool>>,
}

impl AcceptLicense {
    fn stop(&mut self) {
        if let Some(running) = self.running.take() {
            running.store(false, Ordering::Relaxed);
        }
    }
}

impl Feature for AcceptLicense {
    fn id(&self) -> FeatureId {
        FeatureId::DmgAcceptLicense
    }

    fn enable(&mut self, _host: &dyn Host) -> Result<()> {
        const PACE: Duration = Duration::from_millis(600);
        self.stop();
        let running = Arc::new(AtomicBool::new(true));
        self.running = Some(running.clone());
        background(self.id(), move || {
            while running.load(Ordering::Relaxed) {
                if let Err(error) = disk_image::accept_license() {
                    log::error(format_args!("the license window: {error:#}"));
                }
                std::thread::sleep(PACE);
            }
            Ok(())
        });
        Ok(())
    }

    fn disable(&mut self, _host: &dyn Host) -> Result<()> {
        self.stop();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    struct Folders(PathBuf);

    impl Folders {
        fn new(name: &str) -> Result<Self> {
            let root = std::env::temp_dir().join(format!("nitfix-dmg-{name}-{}", std::process::id()));
            for folder in ["Volume", "Applications", "Trash"] {
                fs::create_dir_all(root.join(folder))?;
            }
            Ok(Self(root))
        }

        fn at(&self, path: &str) -> PathBuf {
            self.0.join(path)
        }

        fn app(&self, path: &str, content: &str) -> Result<PathBuf> {
            let app = self.at(path);
            fs::create_dir_all(app.join("Contents"))?;
            fs::write(app.join("Contents/version"), content)?;
            Ok(app)
        }

        fn version(&self, path: &str) -> Option<String> {
            fs::read_to_string(self.at(path).join("Contents/version")).ok()
        }

        fn install(&self, app: &Path, copy: impl Fn(&Path, &Path) -> Result<()>) -> Result<PathBuf> {
            install(app, &self.at("Applications"), copy, |old| {
                let moved = self.at("Trash").join(old.file_name().context("name")?);
                fs::rename(old, &moved)?;
                Ok(moved)
            })
        }

        fn is_clean(&self) -> Result<bool> {
            Ok(!fs::read_dir(self.at("Applications"))?
                .any(|entry| entry.is_ok_and(|entry| entry.file_name().to_string_lossy().starts_with('.'))))
        }
    }

    impl Drop for Folders {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_new_version_replaces_the_old_one_which_goes_to_the_trash() -> Result<()> {
        let folders = Folders::new("replace")?;
        let app = folders.app("Volume/Sample.app", "2")?;
        folders.app("Applications/Sample.app", "1")?;
        folders.install(&app, copy)?;
        assert_eq!(folders.version("Applications/Sample.app").as_deref(), Some("2"));
        assert_eq!(folders.version("Trash/Sample.app").as_deref(), Some("1"));
        assert_eq!(folders.version("Volume/Sample.app").as_deref(), Some("2"));
        assert!(folders.is_clean()?);
        Ok(())
    }

    #[test]
    fn a_failed_copy_or_move_keeps_the_installed_version() -> Result<()> {
        let folders = Folders::new("fail")?;
        let app = folders.app("Volume/Sample.app", "2")?;
        folders.app("Applications/Sample.app", "1")?;
        let partial = |_: &Path, to: &Path| {
            fs::create_dir_all(to)?;
            bail!("disk full")
        };
        assert!(folders.install(&app, partial).is_err());
        assert_eq!(folders.version("Applications/Sample.app").as_deref(), Some("1"));
        // A copy that reports success but left nothing makes the final move fail.
        assert!(folders.install(&app, |_, _| Ok(())).is_err());
        assert_eq!(folders.version("Applications/Sample.app").as_deref(), Some("1"));
        assert!(folders.version("Trash/Sample.app").is_none() && folders.is_clean()?);
        Ok(())
    }

    #[test]
    fn a_link_in_applications_is_replaced_without_touching_its_target() -> Result<()> {
        let folders = Folders::new("link")?;
        let app = folders.app("Volume/Sample.app", "2")?;
        let elsewhere = folders.app("Elsewhere.app", "1")?;
        symlink(&elsewhere, folders.at("Applications/Sample.app"))?;
        folders.install(&app, copy)?;
        assert_eq!(folders.version("Applications/Sample.app").as_deref(), Some("2"));
        assert_eq!(folders.version("Elsewhere.app").as_deref(), Some("1"));
        assert!(!folders.at("Applications/Sample.app").is_symlink());
        Ok(())
    }

    #[test]
    fn the_app_of_a_volume_is_found_among_other_items() -> Result<()> {
        let folders = Folders::new("content")?;
        let volume = folders.at("Volume");
        assert_eq!(content(&volume)?, None);
        symlink("/Applications", volume.join("Applications"))?;
        symlink("/System/Applications/TextEdit.app", volume.join("Alias.app"))?;
        fs::write(volume.join("Setup.pkg"), "")?;
        folders.app("Volume/.Hidden.app", "")?;
        folders.app("Volume/Uninstall Sample.app", "")?;
        assert_eq!(content(&volume)?, Some(Content::Installer(volume.join("Setup.pkg"))));
        folders.app("Volume/Vol.app", "")?;
        folders.app("Volume/A tool.app", "")?;
        assert_eq!(content(&volume)?, Some(Content::App(volume.join("Vol.app"))));
        Ok(())
    }

    #[test]
    fn installer_apps_are_opened_rather_than_copied() -> Result<()> {
        let folders = Folders::new("installer")?;
        let app = folders.app("Volume/Install Sample.app", "")?;
        assert_eq!(content(&folders.at("Volume"))?, Some(Content::Installer(app)));
        Ok(())
    }
}
