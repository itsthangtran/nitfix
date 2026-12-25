//! Names new screenshots after what they show.

use super::{
    copy,
    intake::{self, FileKey, Intake, Shot},
    move_numbered,
};
use crate::options;
use anyhow::{Context, Result, bail};
use nitfix_core::{Feature, FeatureId, Host, Signal, settings::OptionSpec};
use nitfix_platform::{
    ai::{self, Description, NameStyle},
    apps, file_meta, log, result_panel, spotlight_meta,
};
use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::SystemTime,
};

const HISTORY: usize = 64;
/// These come forward to take the screenshot and are never what it shows.
const TOOLS: [&str; 5] = [
    "com.apple.screencaptureui",
    "com.apple.Screenshot",
    "pl.maketheweb.cleanshotx",
    "pl.maketheweb.cleanshotx-setapp",
    "io.github.itsthangtran.nitfix",
];

/// Which app was in front, and since when.
#[derive(Default)]
struct Fronts(VecDeque<(SystemTime, String)>);

impl Fronts {
    fn add(&mut self, bundle: &str, name: String, now: SystemTime) {
        if TOOLS.contains(&bundle) || name.is_empty() {
            return;
        }
        if self.0.len() == HISTORY {
            self.0.pop_front();
        }
        self.0.push_back((now, name));
    }

    fn at(&self, time: SystemTime) -> Option<&str> {
        self.0.iter().rev().find(|(since, _)| *since <= time).map(|(_, name)| name.as_str())
    }
}

#[derive(Default)]
pub struct Naming {
    intake: Option<Intake>,
    fronts: Arc<Mutex<Fronts>>,
}

impl Naming {
    fn front(&self, app: Option<apps::App>) {
        if let Some(app) = app {
            self.fronts.lock().unwrap_or_else(PoisonError::into_inner).add(&app.bundle, app.name, SystemTime::now());
        }
    }
}

impl Feature for Naming {
    fn id(&self) -> FeatureId {
        FeatureId::ScreenshotAiNaming
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        let saved = host.options(self.id());
        let style = options::text(&saved, "style", "sentence").to_owned();
        let date = options::text(&saved, "date", "none").to_owned();
        let fronts = self.fronts.clone();
        self.front(apps::frontmost());
        self.intake = Some(Intake::start(move |shot, alive| {
            let app = fronts.lock().unwrap_or_else(PoisonError::into_inner).at(shot.created).map(str::to_owned);
            if let Err(error) = name(shot, alive, &style, &date, app.as_deref()) {
                log::error(format_args!("naming the screenshot failed: {error:#}"));
                result_panel::show_message("exclamationmark.triangle", &format!("Screenshot not renamed. {error:#}"));
            }
            // A failed attempt is not repeated.
            true
        })?);
        Ok(())
    }

    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        self.intake = None;
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, _: &dyn Host) -> Result<()> {
        if let Signal::AppActivated { bundle, pid } = signal {
            self.front(apps::find(bundle).into_iter().find(|app| app.pid == *pid));
        }
        Ok(())
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![
            options::choice(
                "style",
                "Name style",
                "sentence",
                &[("sentence", "Sentence case"), ("title", "Title Case"), ("kebab", "kebab-case")],
            ),
            options::choice(
                "date",
                "Add the date",
                "none",
                &[("none", "Never"), ("start", "At the start"), ("end", "At the end")],
            ),
        ]
    }
}

fn name(shot: &Shot, alive: &AtomicBool, style: &str, date: &str, app: Option<&str>) -> Result<()> {
    let answer = ai::describe_image(&shot.path, NameStyle::parse(style));
    if !alive.load(Ordering::Acquire) {
        return Ok(());
    }
    let day = file_meta::stamp(shot.created, "yyyy-MM-dd");
    let path = match &answer {
        Ok(answer) => rename(&shot.path, shot.key, &compose(answer, style, date, &day)?)?,
        Err(_) => find(&shot.path, shot.key),
    };
    if let Some(path) = path {
        if let Some(app) = app {
            spotlight_meta::add_keyword(&path, app)?;
        }
        if let Ok(Description { description, .. }) = &answer
            && !description.trim().is_empty()
        {
            for key in ["kMDItemDescription", "kMDItemFinderComment"] {
                file_meta::set_spotlight_text(&path, key, description.trim())?;
            }
        }
    }
    answer.map(drop)
}

/// The file name without its extension.
fn compose(answer: &Description, style: &str, date: &str, day: &str) -> Result<String> {
    let clean: String = answer
        .name
        .chars()
        .map(|part| if part == '/' || part == ':' || part.is_control() { ' ' } else { part })
        .collect();
    let separator = if style == "kebab" { "-" } else { " " };
    let words: Vec<_> = clean.split_whitespace().collect();
    let name = words.join(separator);
    let name = name.trim_matches(|end: char| end == '.' || end == '-' || end.is_whitespace());
    if name.is_empty() {
        bail!("Apple Intelligence gave no name");
    }
    // The date at the end must survive the length limit too.
    let name = super::shorten(name, 200);
    Ok(match date {
        "start" => format!("{day}{separator}{name}"),
        "end" => format!("{name}{separator}{day}"),
        _ => name.to_owned(),
    })
}

/// Renames the file unless the user already did. Returns where the file is now, or `None` when
/// it left the folder.
fn rename(path: &Path, key: FileKey, stem: &str) -> Result<Option<PathBuf>> {
    if intake::key(path) != Some(key) {
        return Ok(find(path, key));
    }
    let folder = path.parent().context("The screenshot has no folder")?;
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    ai::remember_name(path)?;
    let separator = if stem.contains(' ') || !stem.contains('-') { " " } else { "-" };
    let renamed = move_numbered(path, folder, stem, separator, &extension)?;
    copy::renamed(path, &renamed);
    Ok(Some(renamed))
}

fn find(path: &Path, key: FileKey) -> Option<PathBuf> {
    if intake::key(path) == Some(key) {
        return Some(path.to_owned());
    }
    fs::read_dir(path.parent()?).ok()?.flatten().map(|entry| entry.path()).find(|path| intake::key(path) == Some(key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn composed(name: &str, style: &str, date: &str) -> Option<String> {
        compose(&Description { name: name.into(), description: String::new() }, style, date, "2026-07-28").ok()
    }

    #[test]
    fn names_are_safe_and_carry_the_date() {
        assert_eq!(composed("Sales: Q1/Q2", "sentence", "none").as_deref(), Some("Sales Q1 Q2"));
        assert_eq!(composed("Blue chart", "sentence", "start").as_deref(), Some("2026-07-28 Blue chart"));
        assert_eq!(composed("blue-chart", "kebab", "end").as_deref(), Some("blue-chart-2026-07-28"));
        assert_eq!(composed("...hidden", "title", "none").as_deref(), Some("hidden"));
        assert_eq!(composed(" /. ", "title", "end"), None);
        assert!(composed(&"long ".repeat(90), "title", "end").is_some_and(|name| name.ends_with("2026-07-28")));
    }

    #[test]
    fn a_name_the_user_gave_stays() -> Result<()> {
        let dir = std::env::temp_dir().canonicalize()?.join(format!("nitfix-naming-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let shot = dir.join("Screenshot.png");
        fs::write(&shot, "x")?;
        let key = intake::key(&shot).context("key")?;
        fs::rename(&shot, dir.join("mine.png"))?;
        assert_eq!(rename(&shot, key, "Chart")?, Some(dir.join("mine.png")));
        // Another file took the old name meanwhile.
        fs::write(&shot, "y")?;
        assert_eq!(rename(&shot, key, "Chart")?, Some(dir.join("mine.png")));
        assert_eq!(fs::read_to_string(&shot)?, "y");
        fs::remove_file(dir.join("mine.png"))?;
        assert_eq!(rename(&shot, key, "Chart")?, None);
        fs::write(dir.join("red-chart.png"), "taken")?;
        let key = intake::key(&shot).context("key")?;
        assert_eq!(rename(&shot, key, "red-chart")?, Some(dir.join("red-chart-2.png")));
        fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn the_keyword_is_the_app_in_front_when_the_picture_was_taken() {
        let at = |seconds| SystemTime::UNIX_EPOCH + Duration::from_secs(seconds);
        let mut fronts = Fronts::default();
        fronts.add("com.apple.Safari", "Safari".into(), at(10));
        fronts.add("pl.maketheweb.cleanshotx", "CleanShot X".into(), at(20));
        fronts.add("com.apple.Notes", "Notes".into(), at(30));
        assert_eq!(fronts.at(at(5)), None);
        assert_eq!(fronts.at(at(25)), Some("Safari"));
        assert_eq!(fronts.at(at(30)), Some("Notes"));
    }
}
