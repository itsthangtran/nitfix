//! Facts shown right in the menu. A click copies them.

use crate::{
    clip::copy,
    jobs, kinds,
    tool::{Form, Look, Spec, Task, count},
    video,
};
use anyhow::{Context, Result, bail};
use nitfix_core::{Output, ipc::MenuEntry};
use nitfix_platform::{file_meta, panels, vision};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

pub const DIMENSIONS: Spec = Spec::new(|task| {
    let size = dimensions(only(task)?).context("The dimensions are unknown")?;
    copy(size_text(size))
})
.menu(|look| {
    let Some(fact) = look.one().filter(|fact| fact.form == Form::File) else { return Vec::new() };
    if !kinds::is_image(&fact.extension) && !kinds::is_video(&fact.extension) {
        return Vec::new();
    }
    let path = fact.path.clone();
    let size = jobs::within(Duration::from_millis(40), move || dimensions(&path)).flatten();
    size.map(|size| look.row(format!("Dimensions: {}", size_text(size)), "aspectratio")).into_iter().collect()
});

pub const SIZE: Spec = Spec::new(size_run).menu(size_menu);

pub const CREATED: Spec =
    Spec::new(|task| copy_date(task, created)).menu(|look| date_row(look, "Created", "calendar.badge.plus", created));
pub const MODIFIED: Spec = Spec::new(|task| copy_date(task, modified))
    .menu(|look| date_row(look, "Modified", "calendar.badge.clock", modified));
pub const ADDED: Spec = Spec::new(|task| copy_date(task, file_meta::date_added))
    .menu(|look| date_row(look, "Added", "calendar", file_meta::date_added));

pub const BUNDLE_ID: Spec =
    Spec::new(|task| copy(app_id(only(task)?)?)).menu(|look| app_row(look, "Bundle ID", |bundle| bundle.id));
pub const VERSION: Spec = Spec::new(|task| {
    let bundle = file_meta::bundle(only(task)?).context("This is not an app")?;
    copy(bundle.version.context("The app does not tell its version")?)
})
.menu(|look| app_row(look, "Version", |bundle| bundle.version));

fn only(task: &Task) -> Result<&Path> {
    match task.items()? {
        [path] => Ok(path),
        _ => bail!("Select one item first"),
    }
}

pub fn app_id(app: &Path) -> Result<String> {
    file_meta::bundle(app).and_then(|bundle| bundle.id).context("This is not an app")
}

fn app_row(look: &Look, label: &str, read: fn(file_meta::Bundle) -> Option<String>) -> Vec<MenuEntry> {
    let bundle = look.one().filter(|fact| fact.is_app()).and_then(|fact| file_meta::bundle(&fact.path));
    bundle.and_then(read).map(|value| look.row(format!("{label}: {value}"), "app.badge")).into_iter().collect()
}

fn dimensions(path: &Path) -> Option<(i64, i64)> {
    if kinds::is_image(&crate::tool::extension(path)) {
        return vision::image_size(path);
    }
    // Spotlight knows formats without a readable header, once it has indexed the file.
    video::size(path).or_else(|| {
        Some((
            file_meta::spotlight_number(path, "kMDItemPixelWidth")?,
            file_meta::spotlight_number(path, "kMDItemPixelHeight")?,
        ))
    })
}

fn size_text((width, height): (i64, i64)) -> String {
    format!("{width} × {height}")
}

fn created(path: &Path) -> Option<SystemTime> {
    fs::symlink_metadata(path).ok()?.created().ok()
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::symlink_metadata(path).ok()?.modified().ok()
}

fn date_row(look: &Look, label: &str, symbol: &str, read: fn(&Path) -> Option<SystemTime>) -> Vec<MenuEntry> {
    let date = look.one().and_then(|fact| read(&fact.path));
    date.map(|date| look.row(format!("{label}: {}", file_meta::format_date(date)), symbol)).into_iter().collect()
}

fn copy_date(task: &Task, read: fn(&Path) -> Option<SystemTime>) -> Result<Output> {
    copy(file_meta::format_date(read(only(task)?).context("The date is unknown")?))
}

/// Total size of the items, or `None` when the deadline passes first. Links are not followed.
fn total(items: &[PathBuf], deadline: Option<Instant>) -> Option<u64> {
    let mut waiting = items.to_vec();
    let mut sum = 0;
    while let Some(path) = waiting.pop() {
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return None;
        }
        let Ok(metadata) = fs::symlink_metadata(&path) else { continue };
        if metadata.is_dir() {
            waiting.extend(fs::read_dir(&path).into_iter().flatten().flatten().map(|entry| entry.path()));
        } else {
            sum += metadata.len();
        }
    }
    Some(sum)
}

/// Decimal units, as Finder counts.
fn bytes_text(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["KB", "MB", "GB", "TB", "PB"];
    if bytes < 1000 {
        return count(bytes as usize, "byte");
    }
    let mut value = bytes as f64 / 1000.0;
    let mut unit = 0;
    while value >= 999.95 && unit + 1 < UNITS.len() {
        value /= 1000.0;
        unit += 1;
    }
    let digits = usize::from(unit > 0) + usize::from(unit > 1);
    let text = format!("{value:.digits$}");
    let text = if digits > 0 { text.trim_end_matches('0').trim_end_matches('.') } else { &text };
    format!("{text} {}", UNITS[unit])
}

fn size_menu(look: &Look) -> Vec<MenuEntry> {
    if !look.has_items() {
        return Vec::new();
    }
    let paths: Vec<_> = look.paths.to_vec();
    let quick = jobs::within(Duration::from_millis(30), move || {
        total(&paths, Some(Instant::now() + Duration::from_millis(25)))
    });
    let title = match quick.flatten() {
        Some(size) => format!("Size: {}", bytes_text(size)),
        None => "Calculate Size".to_owned(),
    };
    vec![look.row(title, "internaldrive")]
}

fn size_run(task: &Task) -> Result<Output> {
    let started = Instant::now();
    let text = bytes_text(total(task.items()?, None).unwrap_or_default());
    // The menu could not show a size that takes this long.
    if started.elapsed() > Duration::from_millis(25) {
        panels::alert(&text, &format!("Size of {}. It is on the clipboard.", count(task.paths.len(), "item")));
    }
    copy(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::Scratch;

    #[test]
    fn sizes_read_like_finder() {
        assert_eq!(bytes_text(0), "0 bytes");
        assert_eq!(bytes_text(1), "1 byte");
        assert_eq!(bytes_text(999), "999 bytes");
        assert_eq!(bytes_text(1000), "1 KB");
        assert_eq!(bytes_text(12_345), "12 KB");
        assert_eq!(bytes_text(999_999), "1 MB");
        assert_eq!(bytes_text(1_234_567), "1.2 MB");
        assert_eq!(bytes_text(5_000_000_000), "5 GB");
        assert_eq!(bytes_text(1_234_000_000), "1.23 GB");
    }

    #[test]
    fn folder_sizes_add_up_without_following_links() -> Result<()> {
        let scratch = Scratch::new();
        scratch.file("a/one", "12345");
        scratch.file("a/b/two", "123");
        std::os::unix::fs::symlink("/usr", scratch.0.join("a/usr"))?;
        let link = "/usr".len() as u64;
        assert_eq!(total(&[scratch.0.join("a")], None), Some(8 + link));
        assert_eq!(total(&[scratch.0.join("a")], Some(Instant::now())), None);
        Ok(())
    }
}
