//! Every way to move and copy items to another folder.

use crate::{
    files,
    jobs::{self, Cancelled},
    tool::{Form, Look, Spec, Task, count, flag, form, list, made, name, option, switch, with_arg},
};
use anyhow::{Result, bail};
use nitfix_core::{
    Output,
    ipc::MenuEntry,
    settings::{Control, OptionSpec},
};
use nitfix_platform::{finder, log, panels, paths};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Move,
    Copy,
}

pub const MOVE_CHOSEN: Spec =
    Spec::new(|task| send(task, Way::Move)).menu(|look| look.entry_if(look.has_items(), "folder"));
pub const COPY_CHOSEN: Spec =
    Spec::new(|task| send(task, Way::Copy)).menu(|look| look.entry_if(look.has_items(), "folder"));
pub const MOVE_SAVED: Spec = Spec::new(|task| send(task, Way::Move)).menu(saved_menu).options(|_| {
    vec![option("folders", "Folders", Control::FolderList), switch("recent", "Show recent folders", false)]
});
pub const COPY_SAVED: Spec = Spec::new(|task| send(task, Way::Copy))
    .menu(saved_menu)
    .options(|_| vec![option("folders", "Folders", Control::FolderList)]);
pub const MOVE_INLINE: Spec =
    Spec::new(|task| send(task, Way::Move)).menu(|look| inline_menu(look, "Move to")).options(inline_options);
pub const COPY_INLINE: Spec =
    Spec::new(|task| send(task, Way::Copy)).menu(|look| inline_menu(look, "Copy to")).options(inline_options);
pub const MOVE_HERE: Spec = Spec::new(|task| bring(task, Way::Move)).menu(here_menu);
pub const COPY_HERE: Spec = Spec::new(|task| bring(task, Way::Copy)).menu(here_menu);

const CHILD_LIMIT: usize = 200;
const RECENT_LIMIT: usize = 5;
/// How long the menu waits for a folder. A disconnected network folder answers late or never.
/// Tests check the result, not the speed of the machine.
const PATIENCE: Duration = Duration::from_millis(if cfg!(test) { 10_000 } else { 30 });

/// Handles every item even when some fail, then reports the failures.
pub fn transfer(items: &[PathBuf], to: &Path, way: Way) -> Result<Vec<PathBuf>> {
    files::each(items, |item| match way {
        Way::Move => files::move_into(item, to),
        Way::Copy => files::copy_into(item, to),
    })
}

/// Desktop, Documents and Downloads until the user saves a list.
fn saved(options: &Value) -> Vec<PathBuf> {
    match list(options, "folders") {
        Some(folders) => folders.into_iter().map(PathBuf::from).collect(),
        None => ["Desktop", "Documents", "Downloads"].map(|name| paths::home().join(name)).into(),
    }
}

/// A place to offer: not where the items already are, and not one of the items.
fn fits(folder: &Path, look: &Look) -> bool {
    look.place() != Some(folder) && !look.paths.iter().any(|path| folder.starts_with(path))
}

fn row(look: &Look, title: String, folder: &Path) -> MenuEntry {
    with_arg(look.row(title, "folder"), json!({ "to": folder }))
}

/// Folders directly inside, or `None` when this folder is missing.
fn children(folder: &Path) -> Option<Vec<PathBuf>> {
    let mut found: Vec<PathBuf> = fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .map(|entry| entry.path())
        .filter(|path| fs::symlink_metadata(path).is_ok_and(|metadata| form(path, &metadata) == Form::Folder))
        .take(CHILD_LIMIT)
        .collect();
    found.sort_by_cached_key(|path| name(path).to_lowercase());
    Some(found)
}

fn saved_menu(look: &Look) -> Vec<MenuEntry> {
    if !look.has_items() {
        return Vec::new();
    }
    let mut rows = Vec::new();
    for folder in saved(look.options) {
        let scanned = folder.clone();
        let inside = match jobs::within(PATIENCE, move || children(&scanned)) {
            Some(None) => continue,
            Some(Some(inside)) => inside,
            None => Vec::new(),
        };
        let mut inside: Vec<_> =
            inside.iter().filter(|child| fits(child, look)).map(|child| row(look, name(child), child)).collect();
        let itself = fits(&folder, look).then(|| row(look, name(&folder), &folder));
        if inside.is_empty() {
            rows.extend(itself);
            continue;
        }
        if let Some(itself) = itself {
            inside.insert(0, itself);
        }
        rows.push(MenuEntry { children: inside, ..look.row(name(&folder), "folder") });
    }
    if flag(look.options, "recent", false) {
        let recent = recent();
        let recent: Vec<_> = recent.iter().filter(|folder| fits(folder, look) && folder.is_dir()).collect();
        if !recent.is_empty() {
            let children = recent.into_iter().map(|folder| row(look, name(folder), folder)).collect();
            rows.push(MenuEntry { children, ..look.row("Recent", "clock") });
        }
    }
    look.submenu("folder", rows)
}

/// The option that limits where a destination shows up.
fn source_key(folder: &Path) -> String {
    format!("only-from:{}", folder.display())
}

fn inline_options(options: &Value) -> Vec<OptionSpec> {
    let mut specs =
        vec![option("folders", "Folders", Control::FolderList), switch("show-icons", "Show folder icons", true)];
    // Defaults need no limits, so these rows start with the first saved folder.
    if list(options, "folders").is_some() {
        let limits = saved(options).into_iter();
        specs.extend(limits.map(|folder| {
            let label = format!("Show “{}” only for items inside", name(&folder));
            option(&source_key(&folder), &label, Control::FolderList)
        }));
    }
    specs
}

fn inline_menu(look: &Look, verb: &str) -> Vec<MenuEntry> {
    let Some(place) = look.place().filter(|_| look.has_items()) else { return Vec::new() };
    let icons = flag(look.options, "show-icons", true);
    saved(look.options)
        .iter()
        .filter(|folder| fits(folder, look) && allowed(look.options, folder, place))
        .map(|folder| {
            let row = row(look, format!("{verb} {}", name(folder)), folder);
            if icons { row } else { MenuEntry { symbol: None, ..row } }
        })
        .collect()
}

fn allowed(options: &Value, folder: &Path, place: &Path) -> bool {
    let sources = list(options, &source_key(folder)).unwrap_or_default();
    sources.is_empty() || sources.iter().any(|source| place.starts_with(source))
}

fn here_menu(look: &Look) -> Vec<MenuEntry> {
    look.entry_if(look.folder().is_some(), "square.and.arrow.down")
}

fn send(task: &Task, way: Way) -> Result<Output> {
    // Read first, while the click is still fresh.
    let show = panels::shift_held() || flag(&task.args, "show", false);
    let items = task.items()?;
    let to = match task.arg("to") {
        Some(to) => PathBuf::from(to),
        None => {
            let (verb, button) = if way == Way::Move { ("Move", "Move") } else { ("Copy", "Copy") };
            let message = format!("{verb} {} to this folder", count(items.len(), "item"));
            ask(&panels::Choice {
                message: &message,
                button,
                start: items[0].parent(),
                folders: true,
                ..Default::default()
            })?
            .remove(0)
        }
    };
    let sent = transfer(items, &to, way);
    remember(&to);
    let sent = sent?;
    if show {
        finder::reveal(&sent)?;
    }
    Ok(made(sent))
}

fn ask(choice: &panels::Choice) -> Result<Vec<PathBuf>> {
    let chosen = panels::choose_paths(choice)?;
    if chosen.is_empty() { Err(Cancelled.into()) } else { Ok(chosen) }
}

fn bring(task: &Task, way: Way) -> Result<Output> {
    let to = task.folder()?;
    // A shortcut names the items; the menu asks for them.
    let items = match list(&task.args, "from") {
        Some(from) => from.into_iter().map(PathBuf::from).collect(),
        None => {
            let (verb, button) = if way == Way::Move { ("move", "Move Here") } else { ("copy", "Copy Here") };
            let message = format!("Choose items to {verb} into “{}”", name(&to));
            ask(&panels::Choice {
                message: &message,
                button,
                files: true,
                folders: true,
                multiple: true,
                ..Default::default()
            })?
        }
    };
    if items.is_empty() {
        bail!("Nothing was chosen");
    }
    transfer(&items, &to, way).map(made)
}

static RECENT: Mutex<()> = Mutex::new(());

fn recent_file() -> PathBuf {
    paths::support_dir().join("recent-folders.json")
}

fn recent() -> Vec<PathBuf> {
    fs::read(recent_file()).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

fn with_recent(mut folders: Vec<PathBuf>, folder: &Path) -> Vec<PathBuf> {
    folders.retain(|known| known != folder);
    folders.insert(0, folder.to_owned());
    folders.truncate(RECENT_LIMIT);
    folders
}

fn remember(folder: &Path) {
    let _guard = RECENT.lock().unwrap_or_else(PoisonError::into_inner);
    let folders = with_recent(recent(), folder);
    let saved = fs::create_dir_all(paths::support_dir())
        .map_err(anyhow::Error::from)
        .and_then(|()| Ok(fs::write(recent_file(), serde_json::to_vec(&folders)?)?));
    if let Err(error) = saved {
        log::error(format_args!("recent folders were not saved: {error:#}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::Scratch;
    use nitfix_core::FeatureId;
    use std::sync::Arc;

    fn look<'a>(paths: &'a [PathBuf], options: &'a Value) -> Look<'a> {
        let facts = paths.iter().map(|path| crate::tool::Fact {
            path: path.clone(),
            form: Form::File,
            metadata: fs::symlink_metadata(path).expect("metadata"),
            extension: String::new(),
        });
        Look { id: FeatureId::FinderMenuMoveTo, paths, container: None, options, facts: Arc::new(facts.collect()) }
    }

    #[test]
    fn the_submenu_nests_direct_subfolders_and_skips_missing_folders() {
        let scratch = Scratch::new();
        let item = [scratch.file("from/a.txt", "")];
        scratch.folder("to/Zeta");
        scratch.folder("to/alpha/deep");
        scratch.folder("to/.hidden");
        scratch.folder("to/Some.app/Contents");
        let empty = scratch.folder("empty");
        let options = json!({ "folders": [scratch.0.join("to"), scratch.0.join("missing"), empty] });
        let menu = saved_menu(&look(&item, &options));
        let titles = |rows: &[MenuEntry]| rows.iter().map(|row| row.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles(&menu[0].children), ["to", "empty"]);
        assert_eq!(titles(&menu[0].children[0].children), ["to", "alpha", "Zeta"]);
        assert_eq!(menu[0].children[1].arg, json!({ "to": empty }));
    }

    #[test]
    fn inline_rows_respect_source_limits_and_the_current_folder() {
        let scratch = Scratch::new();
        let item = [scratch.file("from/a.txt", "")];
        let (to, from, other) = (scratch.folder("to"), scratch.0.join("from"), scratch.folder("other"));
        let limited = json!({ "folders": [&to, &from], source_key(&to): [&other] });
        assert!(inline_menu(&look(&item, &limited), "Move to").is_empty());
        let open = json!({ "folders": [&to, &from], source_key(&to): [&scratch.0], "show-icons": false });
        let rows = inline_menu(&look(&item, &open), "Move to");
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].title.as_str(), &rows[0].symbol), ("Move to to", &None));
    }

    #[test]
    fn recent_folders_are_unique_newest_first_and_few() {
        let folders = (0..5).map(|index| PathBuf::from(format!("/{index}"))).collect();
        let folders = with_recent(folders, Path::new("/3"));
        assert_eq!(folders, ["/3", "/0", "/1", "/2", "/4"].map(PathBuf::from));
        assert_eq!(with_recent(folders, Path::new("/new")).len(), 5);
    }
}
