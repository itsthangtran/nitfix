//! Items that change a file's flags, dates, icon or embedded metadata, and read QR codes.

use crate::{
    clip, files, jxl, kinds,
    tool::{Form, Spec, Task, extension, made, name, with_arg},
};
use anyhow::{Context, Result, bail};
use nitfix_core::Output;
use nitfix_platform::{file_meta, panels, process, vision};
use serde_json::json;
use std::{
    fs::{self, File},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

pub const TOUCH: Spec = Spec::new(|task| each(task, |path| Ok(File::open(path)?.set_modified(SystemTime::now())?)))
    .menu(|look| look.entry_if(look.has_items(), "clock.arrow.circlepath"));
pub const LOCK: Spec = Spec::new(|task| each(task, |path| file_meta::set_locked(path, true)))
    .menu(|look| look.entry_if(look.has_items() && !look.all(|fact| file_meta::is_locked(&fact.metadata)), "lock"));
pub const UNLOCK: Spec = Spec::new(|task| each(task, |path| file_meta::set_locked(path, false)))
    .menu(|look| look.entry_if(look.facts.iter().any(|fact| file_meta::is_locked(&fact.metadata)), "lock.open"));
pub const UNQUARANTINE: Spec = Spec::new(|task| each(task, file_meta::unquarantine)).menu(|look| {
    look.entry_if(look.facts.iter().any(|fact| file_meta::is_quarantined(&fact.path)), "checkmark.shield")
});
pub const EXECUTABLE: Spec = Spec::new(|task| each(task, make_executable)).menu(|look| {
    let plain = look.all(|fact| {
        fact.form == Form::File && fact.metadata.permissions().mode() & 0o111 == 0 && !never_runs(&fact.extension)
    });
    look.entry_if(plain, "terminal")
});
pub const COLOR: Spec = Spec::new(color_run).menu(|look| {
    if !look.all(|fact| fact.form == Form::Folder) {
        return Vec::new();
    }
    let rows = COLORS.map(|(name, _)| with_arg(look.row(name, "folder.fill"), json!({ "color": name })));
    let none = with_arg(look.row("None", "folder"), json!({ "color": "None" }));
    look.submenu("paintpalette", rows.into_iter().chain([none]).collect())
});
pub const QR: Spec = Spec::new(qr_run).menu(|look| {
    look.entry_if(look.all(|fact| fact.form == Form::File && kinds::is_image(&fact.extension)), "qrcode.viewfinder")
});
pub const PRINT: Spec = Spec::new(print_run)
    .menu(|look| look.entry_if(look.all(|fact| fact.form == Form::File && prints(&fact.extension)), "printer"));
pub const REMOVE_LOCATION: Spec = Spec::new(|task| strip_all(task, false)).menu(|look| {
    // Reads headers only, and of a few files.
    let located = look.all(|fact| fact.form == Form::File && kinds::is_strippable(&fact.extension))
        && look.facts.iter().take(20).any(|fact| has_location(&fact.path));
    look.entry_if(located, "location.slash")
});
pub const REMOVE_METADATA: Spec = Spec::new(|task| strip_all(task, true)).menu(|look| {
    look.entry_if(look.all(|fact| fact.form == Form::File && kinds::is_strippable(&fact.extension)), "eraser")
});

/// Shades that stay readable once mixed with the light and dark parts of the icon.
const COLORS: [(&str, (f64, f64, f64)); 8] = [
    ("Red", (1.0, 0.23, 0.19)),
    ("Orange", (1.0, 0.58, 0.0)),
    ("Yellow", (1.0, 0.8, 0.0)),
    ("Green", (0.2, 0.78, 0.35)),
    ("Blue", (0.0, 0.48, 1.0)),
    ("Purple", (0.69, 0.32, 0.87)),
    ("Pink", (1.0, 0.18, 0.55)),
    ("Gray", (0.56, 0.56, 0.58)),
];

fn each(task: &Task, work: impl FnMut(&Path) -> Result<()>) -> Result<Output> {
    let items = task.items()?;
    files::each(items, work)?;
    Ok(made(items.to_vec()))
}

fn never_runs(extension: &str) -> bool {
    kinds::is_image(extension) || kinds::is_video(extension) || matches!(extension, "pdf" | "html" | "htm" | "json")
}

fn make_executable(path: &Path) -> Result<()> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() {
        bail!("not a file");
    }
    let mut permissions = metadata.permissions();
    // Whoever may read it may run it, as `chmod +x` does with the usual mask.
    let mode = permissions.mode();
    permissions.set_mode(mode | (mode & 0o444) >> 2);
    Ok(fs::set_permissions(path, permissions)?)
}

fn parse_hex(text: &str) -> Option<(f64, f64, f64)> {
    let digits = text
        .strip_prefix('#')
        .filter(|digits| digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_hexdigit()))?;
    let part = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok().map(|value| f64::from(value) / 255.0);
    Some((part(0)?, part(2)?, part(4)?))
}

fn color_run(task: &Task) -> Result<Output> {
    let wanted = task.arg("color").context("Choose a color from the menu")?;
    let color = match COLORS.iter().find(|(name, _)| name.eq_ignore_ascii_case(wanted)) {
        Some((_, color)) => Some(*color),
        None if wanted.eq_ignore_ascii_case("none") => None,
        None => Some(parse_hex(wanted).with_context(|| format!("{wanted} is not a folder color or #RRGGBB"))?),
    };
    each(task, |path| if path.is_dir() { file_meta::set_folder_color(path, color) } else { bail!("not a folder") })
}

fn qr_run(task: &Task) -> Result<Output> {
    let mut codes: Vec<String> = Vec::new();
    for code in files::each(task.items()?, vision::barcodes)?.into_iter().flatten() {
        if !codes.contains(&code) {
            codes.push(code);
        }
    }
    if codes.is_empty() {
        bail!("No QR code was found");
    }
    clip::copy(codes.join("\n"))
}

fn prints(extension: &str) -> bool {
    !kinds::is_archive(extension) && !kinds::is_audio(extension) && !kinds::is_video(extension)
}

fn print(path: &Path) -> Result<()> {
    let kind = extension(path);
    if path.is_dir() || !prints(&kind) {
        bail!("this kind of item cannot be printed");
    }
    if kind == "pdf" {
        process::run("/usr/bin/lp", &["--".as_ref(), path.as_os_str()], Duration::from_secs(60)).map(|_| ())
    } else if kinds::is_image(&kind) {
        panels::print(path, true)
    } else if kinds::is_rich(&kind) || kinds::looks_like_text(&fs::read(path)?) {
        panels::print(path, false)
    } else {
        panels::print_with_app(path)
    }
}

fn print_run(task: &Task) -> Result<Output> {
    // Checked once, because the tools explain a missing printer poorly.
    let printer = process::output("/usr/bin/lpstat", &["-d"], Duration::from_secs(10))?;
    if !String::from_utf8_lossy(&printer.stdout).contains(':') {
        bail!("Add a default printer in System Settings > Printers & Scanners first");
    }
    each(task, print)
}

fn has_location(path: &Path) -> bool {
    if extension(path) == "jxl" {
        fs::read(path).is_ok_and(|bytes| jxl::has_location(&bytes))
    } else {
        vision::has_location(path)
    }
}

fn strip_all(task: &Task, everything: bool) -> Result<Output> {
    each(task, |path| strip(path, everything, &file_meta::trash).map(|_| ()))
}

/// Replaces an image with a clean copy once the untouched original is safe in the Trash.
fn strip(path: &Path, everything: bool, trash: &dyn Fn(&Path) -> Result<PathBuf>) -> Result<bool> {
    let kind = extension(path);
    if !kinds::is_strippable(&kind) {
        bail!("Metadata can be removed from JPEG, JPEG XL, HEIC, PNG and TIFF images");
    }
    if !everything && !has_location(path) {
        return Ok(false);
    }
    if file_meta::is_locked(&fs::metadata(path)?) {
        bail!("The file is locked");
    }
    // Links lead to the image that is meant.
    let path = &path.canonicalize()?;
    let folder = path.parent().context("The image has no folder")?;
    let clean = files::Partial::new(folder);
    if kind == "jxl" {
        fs::write(&clean.0, jxl::strip(&fs::read(path)?, everything)?)?;
    } else {
        vision::write_stripped(path, &clean.0, everything)?;
    }
    let keep = files::Partial::new(&std::env::temp_dir());
    fs::create_dir(&keep.0)?;
    let original = files::copy_as(path, &keep.0, &name(path))?;
    trash(&original).context("The original could not be kept in the Trash, so nothing was changed")?;
    file_meta::replace_item(path, &clean.0)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::Scratch;

    #[test]
    fn stripping_keeps_the_original_and_changes_nothing_when_that_fails() -> Result<()> {
        let scratch = Scratch::new();
        let image = scratch.0.join("photo.jxl");
        let before = jxl::tests::sample();
        fs::write(&image, &before)?;
        assert!(strip(&image, false, &|_| bail!("no Trash")).is_err());
        assert_eq!(fs::read(&image)?, before);
        let trash = scratch.folder("trash");
        assert!(strip(&image, false, &|path| files::move_into(path, &trash))?);
        assert_eq!(fs::read(trash.join("photo.jxl"))?, before);
        assert!(!has_location(&image));
        assert!(!strip(&image, false, &|_| bail!("must not be called"))?);
        assert_eq!(scratch.list(), ["photo.jxl", "trash/", "trash/photo.jxl"]);
        Ok(())
    }

    #[test]
    fn only_readers_may_run_the_file() -> Result<()> {
        let scratch = Scratch::new();
        let file = scratch.file("run.sh", "");
        fs::set_permissions(&file, fs::Permissions::from_mode(0o640))?;
        make_executable(&file)?;
        assert_eq!(fs::metadata(&file)?.permissions().mode() & 0o777, 0o750);
        assert!(make_executable(&scratch.0).is_err());
        Ok(())
    }

    #[test]
    fn hex_colors_need_exactly_six_digits() {
        assert_eq!(parse_hex("#ff0033"), Some((1.0, 0.0, 0.2)));
        for text in ["ff0033", "#fff", "#ff00333", "#+f0033", "#é0033"] {
            assert_eq!(parse_hex(text), None, "{text}");
        }
    }

    #[test]
    fn folders_can_be_touched_too() -> Result<()> {
        let scratch = Scratch::new();
        let folder = scratch.folder("a");
        File::open(&folder)?.set_modified(SystemTime::UNIX_EPOCH)?;
        (File::open(&folder)?).set_modified(SystemTime::now())?;
        assert!(fs::metadata(&folder)?.modified()?.elapsed()? < Duration::from_secs(60));
        Ok(())
    }
}
