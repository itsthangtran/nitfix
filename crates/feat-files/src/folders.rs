//! Flatten, combine, folder tree and delete.

use crate::{
    files,
    jobs::Cancelled,
    tool::{Form, Look, Spec, Task, count, flag, form, made, name, said},
};
use anyhow::{Context, Result, bail};
use nitfix_core::{Output, ipc::MenuEntry};
use nitfix_platform::{file_meta, panels, pasteboard};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const FLATTEN: Spec = Spec::new(flatten_run).menu(flatten_menu);
pub const COMBINE: Spec = Spec::new(combine_run).menu(|look| {
    look.entry_if(look.paths.len() > 1 && look.all(|fact| fact.form == Form::Folder), "arrow.triangle.merge")
});
pub const TREE: Spec = Spec::new(tree_run).menu(|look| {
    look.entry_if(look.container.is_some() || look.all(|fact| fact.form == Form::Folder), "list.bullet.indent")
});
pub const DELETE: Spec = Spec::new(delete_run).menu(|look| look.entry_if(look.has_items(), "trash.slash"));

const TREE_LIMIT: usize = 1000;

fn is_plain_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| form(path, &metadata) == Form::Folder)
}

/// Every entry by name, so results do not depend on the disk's order.
fn entries(dir: &Path) -> Result<Vec<PathBuf>> {
    let read = || fs::read_dir(dir)?.map(|entry| Ok(entry?.path())).collect::<std::io::Result<Vec<_>>>();
    let mut all = read().with_context(|| format!("{} could not be read", name(dir)))?;
    all.sort_by_cached_key(|path| sort_key(path));
    Ok(all)
}

fn sort_key(path: &Path) -> (String, String) {
    let name = name(path);
    (name.to_lowercase(), name)
}

/// Looks at no more than a few hundred entries, so a menu opens at once.
fn has_nested_files(dir: &Path) -> bool {
    let mut left = 300;
    let mut waiting = vec![dir.to_owned()];
    while let Some(folder) = waiting.pop() {
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            if left == 0 {
                return true;
            }
            left -= 1;
            let path = entry.path();
            if is_plain_folder(&path) {
                waiting.push(path);
            } else if folder != dir && !files::is_folder_note(&path) {
                return true;
            }
        }
    }
    false
}

fn flatten_menu(look: &Look) -> Vec<MenuEntry> {
    look.entry_if(look.folder().is_some_and(has_nested_files), "rectangle.compress.vertical")
}

/// Nested files in order, and the folders that held them, deepest first.
fn nested(dir: &Path, top: bool, items: &mut Vec<PathBuf>, folders: &mut Vec<PathBuf>) -> Result<()> {
    for path in entries(dir)? {
        if is_plain_folder(&path) {
            nested(&path, false, items, folders)?;
            folders.push(path);
        } else if !top && !files::is_folder_note(&path) {
            items.push(path);
        }
    }
    Ok(())
}

/// Removes a folder when nothing but Finder's own notes is left in it.
fn remove_if_empty(folder: &Path) -> Result<bool> {
    let left = entries(folder)?;
    if !left.iter().all(|path| files::is_folder_note(path)) {
        return Ok(false);
    }
    for note in left {
        fs::remove_file(note)?;
    }
    fs::remove_dir(folder).with_context(|| format!("{} could not be removed", name(folder)))?;
    Ok(true)
}

fn flatten(root: &Path, items: &[PathBuf], folders: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let moved = files::each(items, |item| files::move_into(item, root));
    let removed = files::each(folders, remove_if_empty);
    let moved = moved?;
    removed?;
    Ok(moved)
}

fn flatten_run(task: &Task) -> Result<Output> {
    let root = task.folder()?;
    let (mut items, mut folders) = (Vec::new(), Vec::new());
    nested(&root, true, &mut items, &mut folders)?;
    if items.is_empty() {
        bail!("{} has no files in subfolders", name(&root));
    }
    let message = format!(
        "{} from subfolders will move to the top of the folder. Empty subfolders are deleted.",
        count(items.len(), "item")
    );
    ask(task, &format!("Flatten “{}”?", name(&root)), &message, "Flatten")?;
    flatten(&root, &items, &folders).map(made)
}

/// Shortcuts that already asked pass `confirmed`.
fn ask(task: &Task, title: &str, message: &str, button: &str) -> Result<()> {
    if flag(&task.args, "confirmed", false) || panels::confirm(title, message, button)? {
        Ok(())
    } else {
        Err(Cancelled.into())
    }
}

/// The folder that receives the rest, and the rest.
fn combine_plan(paths: &[PathBuf]) -> Result<(PathBuf, Vec<PathBuf>)> {
    let mut folders = paths.to_vec();
    folders.sort_by_cached_key(|path| sort_key(path));
    folders.dedup();
    if folders.len() < 2 || !folders.iter().all(|folder| is_plain_folder(folder)) {
        bail!("Select two or more folders first");
    }
    if folders.iter().any(|folder| folders.iter().any(|other| other != folder && other.starts_with(folder))) {
        bail!("One of these folders is inside another");
    }
    let first = folders.remove(0);
    Ok((first, folders))
}

fn combine(into: &Path, folders: &[PathBuf]) -> Result<()> {
    files::each(folders, |folder| {
        let items: Vec<_> = entries(folder)?.into_iter().filter(|path| !files::is_folder_note(path)).collect();
        files::each(&items, |item| files::move_into(item, into))?;
        remove_if_empty(folder)
    })
    .map(|_| ())
}

fn combine_run(task: &Task) -> Result<Output> {
    let (into, folders) = combine_plan(task.items()?)?;
    let from: Vec<_> = folders.iter().map(|folder| format!("“{}”", name(folder))).collect();
    let message = format!("Everything in {} will move there. Emptied folders are deleted.", from.join(", "));
    ask(task, &format!("Combine into “{}”?", name(&into)), &message, "Combine")?;
    combine(&into, &folders)?;
    Ok(made(vec![into]))
}

struct Tree {
    text: String,
    left: usize,
    cut: bool,
}

impl Tree {
    fn add(&mut self, dir: &Path, indent: &str) -> Result<()> {
        let mut rows: Vec<(bool, PathBuf)> = entries(dir)?
            .into_iter()
            .filter(|path| !name(path).starts_with('.') && !files::is_folder_note(path))
            .filter(|path| !fs::symlink_metadata(path).is_ok_and(|metadata| file_meta::is_flagged_hidden(&metadata)))
            .map(|path| (is_plain_folder(&path), path))
            .collect();
        rows.sort_by_key(|(folder, _)| !folder);
        let last = rows.len().saturating_sub(1);
        for (index, (folder, path)) in rows.into_iter().enumerate() {
            if self.left == 0 {
                self.text.push_str(&format!("{indent}└── …\n"));
                self.cut = true;
                return Ok(());
            }
            self.left -= 1;
            let (branch, below) = if index == last { ("└── ", "    ") } else { ("├── ", "│   ") };
            self.text.push_str(&format!("{indent}{branch}{}{}\n", name(&path), if folder { "/" } else { "" }));
            if folder {
                // A folder without access is still part of the tree.
                let _ = self.add(&path, &format!("{indent}{below}"));
            }
        }
        Ok(())
    }
}

fn tree(folder: &Path, limit: usize) -> Result<String> {
    let mut tree = Tree { text: format!("{}/\n", name(folder)), left: limit, cut: false };
    tree.add(folder, "")?;
    if tree.cut {
        tree.text.push_str(&format!("(first {limit} items)\n"));
    }
    Ok(tree.text.trim_end().to_owned())
}

fn tree_run(task: &Task) -> Result<Output> {
    let folders = if task.paths.is_empty() { vec![task.folder()?] } else { task.paths.clone() };
    let text = files::each(&folders, |folder| tree(folder, TREE_LIMIT))?.join("\n\n");
    pasteboard::set_text(&text)?;
    Ok(said(text))
}

fn delete_run(task: &Task) -> Result<Output> {
    let items = task.items()?;
    let title = match items {
        [item] => format!("Delete “{}” immediately?", name(item)),
        _ => format!("Delete {} immediately?", count(items.len(), "item")),
    };
    ask(task, &title, "It will not go to the Trash. You cannot undo this.", "Delete")?;
    files::each(items, |item| Ok(files::remove(item)?))?;
    Ok(Output::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::Scratch;
    use std::os::unix::fs::symlink;

    fn flatten_all(root: &Path) -> Result<Vec<PathBuf>> {
        let (mut items, mut folders) = (Vec::new(), Vec::new());
        nested(root, true, &mut items, &mut folders)?;
        flatten(root, &items, &folders)
    }

    #[test]
    fn flattening_numbers_clashes_and_keeps_packages_and_links_whole() -> Result<()> {
        let scratch = Scratch::new();
        scratch.file("a.txt", "top");
        scratch.file("one/a.txt", "one");
        scratch.file("one/two/a.txt", "two");
        scratch.file("one/.hidden", "h");
        scratch.file("one/.DS_Store", "finder");
        scratch.file("three/Sample.app/Contents/Info.plist", "x");
        let outside = Scratch::new();
        outside.file("safe.txt", "x");
        symlink(&outside.0, scratch.0.join("three/link"))?;
        assert!(has_nested_files(&scratch.0));
        flatten_all(&scratch.0)?;
        assert_eq!(
            scratch.list(),
            [
                ".hidden",
                "Sample.app/",
                "Sample.app/Contents/",
                "Sample.app/Contents/Info.plist",
                "a 2.txt",
                "a 3.txt",
                "a.txt",
                "link"
            ]
        );
        assert_eq!(fs::read_to_string(scratch.0.join("a.txt"))?, "top");
        assert_eq!(outside.list(), ["safe.txt"]);
        assert!(!has_nested_files(&scratch.0));
        Ok(())
    }

    #[test]
    fn a_folder_with_a_file_that_could_not_move_is_kept() -> Result<()> {
        let scratch = Scratch::new();
        let locked = scratch.file("sub/locked.txt", "x");
        scratch.file("sub/free.txt", "x");
        file_meta::set_locked(&locked, true)?;
        let result = flatten_all(&scratch.0);
        file_meta::set_locked(&locked, false)?;
        assert!(result.is_err());
        assert_eq!(scratch.list(), ["free.txt", "sub/", "sub/locked.txt"]);
        Ok(())
    }

    #[test]
    fn combining_fills_the_alphabetically_first_folder() -> Result<()> {
        let scratch = Scratch::new();
        scratch.file("b/x.txt", "b");
        scratch.file("b/sub/y.txt", "b");
        scratch.file("A/x.txt", "a");
        scratch.file("c/.DS_Store", "finder");
        let (into, rest) = combine_plan(&[scratch.0.join("c"), scratch.0.join("b"), scratch.0.join("A")])?;
        assert_eq!(into, scratch.0.join("A"));
        combine(&into, &rest)?;
        assert_eq!(scratch.list(), ["A/", "A/sub/", "A/sub/y.txt", "A/x 2.txt", "A/x.txt"]);
        Ok(())
    }

    #[test]
    fn nested_files_and_single_folders_are_not_combined() {
        let scratch = Scratch::new();
        let inner = scratch.folder("a/b");
        assert!(combine_plan(&[scratch.0.join("a"), inner]).is_err());
        assert!(combine_plan(&[scratch.0.join("a"), scratch.0.join("a")]).is_err());
        assert!(combine_plan(&[scratch.0.join("a"), scratch.file("f", "x")]).is_err());
    }

    #[test]
    fn the_tree_lists_folders_first_without_hidden_files() -> Result<()> {
        let scratch = Scratch::new();
        scratch.file("root/a.txt", "");
        scratch.file("root/z/b.txt", "");
        scratch.file("root/.git/config", "");
        scratch.file("root/App.app/Contents/x", "");
        let root = scratch.0.join("root");
        assert_eq!(tree(&root, 1000)?, "root/\n├── z/\n│   └── b.txt\n├── a.txt\n└── App.app");
        assert_eq!(tree(&root, 2)?, "root/\n├── z/\n│   └── b.txt\n└── …\n(first 2 items)");
        Ok(())
    }
}
