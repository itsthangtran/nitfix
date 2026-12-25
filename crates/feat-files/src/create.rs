//! New text files, templates, folders and symlinks.

use crate::{
    files, finder_ui, jobs,
    tool::{Form, Look, Spec, Task, flag, form, made, name, option, switch, text, with_arg},
};
use anyhow::{Context, Result, bail};
use nitfix_core::{Output, ipc::MenuEntry, settings::Control};
use nitfix_platform::{apps, file_meta, finder, log, paths};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    time::SystemTime,
};

pub const TEXT_FILE: Spec = Spec::new(text_file_run)
    .menu(|look| look.entry_if(look.container.is_some(), "doc.badge.plus"))
    .options(|_| {
        vec![
            option("extension", "Extension", Control::Text { default: "txt".into() }),
            option("name", "Name", Control::Text { default: "Untitled".into() }),
        ]
    });
pub const TEMPLATE: Spec = Spec::new(template_run)
    .menu(template_menu)
    .options(|_| vec![option("folder", "Templates folder", Control::Folder), switch("open", "Open the file after naming it", false)])
    .start(|options, _| {
        let folder = templates(options);
        if let Err(error) = fs::create_dir_all(&folder) {
            log::error(format_args!("the templates folder was not created: {error}"));
        }
    });
pub const FOLDER_INSIDE: Spec = Spec::new(folder_inside_run)
    .menu(|look| look.entry_if(look.one().is_some_and(|fact| fact.form == Form::Folder), "folder.badge.plus"));
pub const SYMLINK: Spec = Spec::new(symlink_run).menu(|look| look.entry_if(look.has_items(), "arrowshape.turn.up.right"));
pub const SYMLINK_ORIGINAL: Spec = Spec::new(original_run)
    .menu(|look| look.entry_if(look.all(|fact| fact.form == Form::Symlink), "arrow.uturn.backward"));

const TEMPLATE_LIMIT: usize = 200;
const TEMPLATE_DEPTH: usize = 5;

/// Creates an empty file and returns it with the first free name.
fn empty_file(dir: &Path, stem: &str, extension: &str) -> Result<PathBuf> {
    // A slash would leave the folder.
    let clean = |text: &str| text.trim().trim_start_matches('.').replace(['/', ':'], "-");
    let (stem, extension) = (clean(stem), clean(extension));
    let stem = if stem.is_empty() { "Untitled" } else { &stem };
    let name = if extension.is_empty() { stem.to_owned() } else { format!("{stem}.{extension}") };
    files::place(dir, &name, false, |path| File::create_new(path).map(|_| ()))
}

fn text_file_run(task: &Task) -> Result<Output> {
    let extension = task.options.get("extension").and_then(Value::as_str).unwrap_or("txt");
    let path = empty_file(&task.place()?, text(&task.options, "name").unwrap_or("Untitled"), extension)?;
    finder_ui::rename(&path)?;
    Ok(made(vec![path]))
}

fn folder_inside_run(task: &Task) -> Result<Output> {
    let path = files::place(&task.folder()?, "untitled folder", true, |path| fs::create_dir(path))?;
    finder_ui::rename(&path)?;
    Ok(made(vec![path]))
}

/// `Documents/Nitfix/Templates`, or the folder Supercharge used when only that one exists.
fn templates(options: &Value) -> PathBuf {
    if let Some(folder) = text(options, "folder") {
        return folder.into();
    }
    let documents = paths::home().join("Documents");
    let (own, other) = (documents.join("Nitfix/Templates"), documents.join("Supercharge/Templates"));
    if !own.is_dir() && other.is_dir() { other } else { own }
}

fn template_menu(look: &Look) -> Vec<MenuEntry> {
    if look.container.is_none() {
        return Vec::new();
    }
    let folder = templates(look.options);
    let mut left = TEMPLATE_LIMIT;
    let mut rows = template_rows(look, &folder, TEMPLATE_DEPTH, &mut left);
    rows.push(with_arg(look.row("Open Templates Folder", "folder.badge.gearshape"), json!({ "open-folder": true })));
    look.submenu("doc.badge.plus", rows)
}

fn template_rows(look: &Look, dir: &Path, depth: usize, left: &mut usize) -> Vec<MenuEntry> {
    let mut found: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| !name(path).starts_with('.') && !files::is_folder_note(path))
        .take(*left)
        .collect();
    *left -= found.len();
    found.sort_by_cached_key(|path| name(path).to_lowercase());
    let mut rows = Vec::new();
    for path in found {
        let folder = fs::metadata(&path).is_ok_and(|metadata| form(&path, &metadata) == Form::Folder);
        let arg = json!({ "template": path });
        if folder {
            let mut children = vec![with_arg(look.row("Copy Whole Folder", "folder.badge.plus"), arg)];
            if depth > 1 {
                children.extend(template_rows(look, &path, depth - 1, left));
            }
            rows.push(MenuEntry { children, ..look.row(name(&path), "folder") });
        } else {
            rows.push(with_arg(look.row(files::split_name(&name(&path)).0, "doc"), arg));
        }
    }
    rows
}

/// Fills in date placeholders. The `-fixed` ones look the same in every region.
pub fn expand(name: &str, now: SystemTime) -> String {
    let mut text = name.to_owned();
    let mut fill = |key: &str, value: &dyn Fn() -> String| {
        if text.contains(key) {
            // Names cannot hold a slash, and Finder shows a colon as one.
            text = text.replace(key, &value().replace('/', "-").replace(':', "."));
        }
    };
    fill("{datetime-fixed}", &|| file_meta::stamp(now, "yyyy-MM-dd HH.mm"));
    fill("{date-fixed}", &|| file_meta::stamp(now, "yyyy-MM-dd"));
    fill("{time-fixed}", &|| file_meta::stamp(now, "HH.mm"));
    fill("{datetime}", &|| format!("{} {}", file_meta::format_day(now, false), file_meta::format_day(now, true)));
    fill("{date}", &|| file_meta::format_day(now, false));
    fill("{time}", &|| file_meta::format_day(now, true));
    text
}

/// Expands names inside a copied folder, deepest first.
fn expand_inside(dir: &Path, now: SystemTime) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if fs::symlink_metadata(&path).is_ok_and(|metadata| form(&path, &metadata) == Form::Folder) {
            expand_inside(&path, now)?;
        }
        let (old, new) = (name(&path), expand(&name(&path), now));
        if old != new {
            files::move_as(&path, dir, &new)?;
        }
    }
    Ok(())
}

fn create_from(template: &Path, dir: &Path, now: SystemTime) -> Result<PathBuf> {
    let new = files::copy_as(template, dir, &expand(&name(template), now))?;
    // A locked template must not lock the new file.
    file_meta::set_locked(&new, false)?;
    let metadata = fs::symlink_metadata(&new)?;
    if form(&new, &metadata) == Form::Folder {
        expand_inside(&new, now)?;
    } else if metadata.is_file() {
        File::open(&new)?.set_modified(now)?;
    }
    Ok(new)
}

fn template_run(task: &Task) -> Result<Output> {
    let folder = templates(&task.options);
    if flag(&task.args, "open-folder", false) {
        fs::create_dir_all(&folder)?;
        apps::open_paths(&[folder], None)?;
        return Ok(Output::default());
    }
    let template = task.arg("template").context("Choose a template from the menu")?;
    // Shortcuts may name a template relative to the folder; an absolute path replaces it.
    let new = create_from(&folder.join(template), &task.place()?, SystemTime::now())?;
    let id = finder_ui::file_id(&new)?;
    finder_ui::rename(&new)?;
    if flag(&task.options, "open", false) && !new.is_dir() {
        let new = new.clone();
        jobs::background(move || {
            let opened = finder_ui::named(&new, id).context("The new file is gone").and_then(|path| apps::open_paths(&[path], None));
            if let Err(error) = opened {
                log::error(format_args!("the new file did not open: {error:#}"));
            }
        });
    }
    Ok(made(vec![new]))
}

fn link_beside(item: &Path, fallback: &Path) -> Result<PathBuf> {
    let target = std::path::absolute(item)?;
    fs::symlink_metadata(&target).with_context(|| format!("{} is gone", name(item)))?;
    let link = |dir: &Path| -> Result<PathBuf> { files::place(dir, &format!("Symlink - {}", name(item)), target.is_dir(), |path| symlink(&target, path)) };
    link(target.parent().unwrap_or(fallback)).or_else(|error| {
        let refused = error.downcast_ref::<io::Error>().is_some_and(|error| {
            matches!(error.kind(), io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem)
        });
        if refused { link(fallback) } else { Err(error) }
    })
}

fn symlink_run(task: &Task) -> Result<Output> {
    let downloads = paths::home().join("Downloads");
    let links = files::each(task.items()?, |item| link_beside(item, &downloads))?;
    finder::reveal(&links)?;
    Ok(made(links))
}

/// Where a symlink points, without following further links.
fn target(link: &Path) -> Result<PathBuf> {
    let to = fs::read_link(link).with_context(|| format!("{} is not a symlink", name(link)))?;
    let place = link.parent().context("The symlink has no folder")?.canonicalize()?;
    let to = place.join(to);
    if fs::symlink_metadata(&to).is_err() {
        bail!("The original of {} no longer exists at {}", name(link), to.display());
    }
    // Cleans `..` out of the folder part and keeps the last name as it is.
    Ok(match (to.parent().and_then(|parent| parent.canonicalize().ok()), to.file_name()) {
        (Some(parent), Some(name)) => parent.join(name),
        _ => to.canonicalize()?,
    })
}

fn original_run(task: &Task) -> Result<Output> {
    let originals = files::each(task.items()?, target)?;
    finder::reveal(&originals)?;
    Ok(made(originals))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::Scratch;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn new_files_never_replace_and_never_leave_the_folder() -> Result<()> {
        let scratch = Scratch::new();
        scratch.file("Untitled.md", "kept");
        assert_eq!(empty_file(&scratch.0, "Untitled", ".md")?, scratch.0.join("Untitled 2.md"));
        assert_eq!(empty_file(&scratch.0, "../up", "")?, scratch.0.join("-up"));
        assert_eq!(empty_file(&scratch.0, " ", "txt")?, scratch.0.join("Untitled.txt"));
        assert_eq!(fs::read_to_string(scratch.0.join("Untitled.md"))?, "kept");
        Ok(())
    }

    #[test]
    fn placeholders_become_valid_name_parts() {
        let now = SystemTime::now();
        let name = expand("Diary {datetime-fixed} {date} {time}.md", now);
        assert!(!name.contains(['/', ':', '{']), "{name}");
        let (day, rest) = name.strip_prefix("Diary ").and_then(|rest| rest.split_once(' ')).expect("date");
        assert_eq!((day.len(), rest.as_bytes()[2]), (10, b'.'));
        assert_eq!(expand("{unknown}.md", now), "{unknown}.md");
    }

    #[test]
    fn whole_template_folders_are_copied_with_names_filled_in() -> Result<()> {
        let scratch = Scratch::new();
        let template = scratch.file("templates/Project {date-fixed}/notes {date-fixed}.md", "body");
        file_meta::set_locked(&template, false)?;
        let to = scratch.folder("to");
        let now = SystemTime::now();
        let new = create_from(&scratch.0.join("templates/Project {date-fixed}"), &to, now)?;
        let day = file_meta::stamp(now, "yyyy-MM-dd");
        assert_eq!(new, to.join(format!("Project {day}")));
        assert_eq!(fs::read_to_string(new.join(format!("notes {day}.md")))?, "body");
        assert!(template.exists());
        Ok(())
    }

    #[test]
    fn links_point_at_absolute_originals_and_fall_back_when_refused() -> Result<()> {
        let scratch = Scratch::new();
        let item = scratch.file("dir/a.txt", "x");
        let fallback = scratch.folder("downloads");
        let link = link_beside(&item, &fallback)?;
        assert_eq!(link, scratch.0.join("dir/Symlink - a.txt"));
        assert_eq!(fs::read_link(&link)?, item);
        assert_eq!(target(&link)?, item);
        fs::set_permissions(scratch.0.join("dir"), fs::Permissions::from_mode(0o555))?;
        let link = link_beside(&item, &fallback);
        fs::set_permissions(scratch.0.join("dir"), fs::Permissions::from_mode(0o755))?;
        assert_eq!(link?, fallback.join("Symlink - a.txt"));
        Ok(())
    }

    #[test]
    fn a_dangling_or_relative_link_is_resolved_from_its_folder() -> Result<()> {
        let scratch = Scratch::new();
        let item = scratch.file("a.txt", "x");
        scratch.folder("sub");
        symlink("../a.txt", scratch.0.join("sub/good"))?;
        symlink("../b.txt", scratch.0.join("sub/bad"))?;
        assert_eq!(target(&scratch.0.join("sub/good"))?, item);
        assert!(target(&scratch.0.join("sub/bad")).is_err());
        assert!(target(&item).is_err());
        Ok(())
    }
}
