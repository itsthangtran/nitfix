//! Opens the newest screenshot.

use super::{Prefs, is_screenshot};
use crate::options;
use anyhow::{Context, Result, bail};
use nitfix_core::{
    Feature, FeatureId, Host, Invocation, Output,
    settings::{Control, OptionSpec},
};
use nitfix_platform::{apps, log, result_panel, screenshot_panel};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, SystemTime},
};

/// Reading the folder can wait for the user the first time macOS asks about it.
const ANSWER_WITHIN: Duration = Duration::from_millis(180);

pub struct Latest;

impl Feature for Latest {
    fn id(&self) -> FeatureId {
        FeatureId::OpenLatestScreenshot
    }

    /// `args.open` = false only returns the paths, `args.count` asks for more than one.
    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        let saved = host.options(self.id());
        let place = options::text(&saved, "open-in", "markup").to_owned();
        let app = options::app(&saved, "app");
        if place == "app" && app.is_none() {
            bail!("Choose an app in the settings of this action");
        }
        let open = options::flag(&invocation.args, "open", true);
        let count = options::number(&invocation.args, "count", 1.0).clamp(1.0, 1000.0) as usize;
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new().name("nitfix-latest".into()).spawn(move || {
            let prefs = Prefs::read();
            let found = newest(&prefs.folder, count, |path| is_screenshot(path, prefs.name.as_deref()));
            let latest = found.as_ref().ok().and_then(|paths| paths.first()).cloned();
            let answered = tx.send(found);
            if let Some(path) = latest.filter(|_| open && answered.is_ok())
                && let Err(error) = show(&path, &place, app.as_deref())
            {
                log::error(format_args!("opening the screenshot failed: {error:#}"));
                result_panel::show_message("exclamationmark.triangle", &format!("{error:#}"));
            }
        })?;
        match rx.recv_timeout(ANSWER_WITHIN) {
            Ok(paths) => Ok(Output { paths: paths?, ..Output::default() }),
            Err(_) if open => Ok(Output::default()),
            Err(_) => bail!("The screenshot folder did not answer. Try again"),
        }
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![
            options::choice(
                "open-in",
                "Open in",
                "markup",
                &[("markup", "Markup"), ("quick-look", "Quick Look"), ("app", "Chosen app")],
            ),
            options::spec("app", "App", Control::App),
        ]
    }
}

fn show(path: &Path, place: &str, app: Option<&str>) -> Result<()> {
    match place {
        "app" => apps::open_paths(&[path.to_owned()], app),
        "quick-look" => screenshot_panel::show(path, false),
        _ => screenshot_panel::show(path, true).or_else(|error| {
            // Preview has the same tools when Quick Look cannot edit the picture.
            log::error(format_args!("{error:#}"));
            screenshot_panel::close();
            apps::open_paths(&[path.to_owned()], Some("com.apple.Preview"))
        }),
    }
}

/// Newest first, by the time the file was made.
fn newest(folder: &Path, count: usize, chosen: impl Fn(&Path) -> bool) -> Result<Vec<PathBuf>> {
    let entries = fs::read_dir(folder).with_context(|| format!("{} cannot be read", folder.display()))?;
    let mut files: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| (entry.metadata(), entry.path()))
        .filter(|(_, path)| chosen(path))
        .filter_map(|(meta, path)| Some((meta.ok()?.created().ok()?, path)))
        .collect();
    if files.is_empty() {
        bail!("There are no screenshots in {}", folder.display());
    }
    files.sort_unstable_by(|a, b| b.cmp(a));
    files.truncate(count);
    Ok(files.into_iter().map(|(_, path)| path).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_screenshots_come_first() -> Result<()> {
        let dir = std::env::temp_dir().canonicalize()?.join(format!("nitfix-latest-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let find = |count| newest(&dir, count, |path| is_screenshot(path, Some("Shot")));
        assert!(find(1).is_err());
        for name in ["Shot z.png", "Shot a.png", "holiday.png", "Shot.txt"] {
            fs::write(dir.join(name), name)?;
            std::thread::sleep(Duration::from_millis(5));
        }
        fs::create_dir(dir.join("Shot dir.png"))?;
        assert_eq!(find(1)?, [dir.join("Shot a.png")]);
        assert_eq!(find(9)?, [dir.join("Shot a.png"), dir.join("Shot z.png")]);
        fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
