//! Moving, copying and removing without ever replacing something that is already there.

use crate::tool::name;
use anyhow::{Context, Result, bail};
use nitfix_platform::{file_meta, log};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

/// Files Finder writes for itself. They describe one folder and mean nothing in another.
pub const FOLDER_NOTES: [&str; 3] = [".DS_Store", ".localized", "Icon\r"];

pub fn is_folder_note(path: &Path) -> bool {
    path.file_name().and_then(|name| name.to_str()).is_some_and(|name| FOLDER_NOTES.contains(&name))
}

/// `("report", ".pdf")`. A leading dot or a long tail with spaces is not an extension.
pub fn split_name(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(at) if at > 0 && at + 1 < name.len() && name.len() - at <= 16 && !name[at..].contains(' ') => {
            name.split_at(at)
        }
        _ => (name, ""),
    }
}

/// `report.pdf`, then `report 2.pdf`, `report 3.pdf`.
pub fn numbered(name: &str, number: usize, folder: bool) -> String {
    let (stem, extension) = if folder { (name, "") } else { split_name(name) };
    if number < 2 { name.to_owned() } else { format!("{stem} {number}{extension}") }
}

/// Tries `create` with `name`, then numbered names, until one is free.
pub fn place(dir: &Path, name: &str, folder: bool, mut create: impl FnMut(&Path) -> io::Result<()>) -> Result<PathBuf> {
    for number in 1..10_000 {
        let path = dir.join(numbered(name, number, folder));
        match create(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error).with_context(|| format!("{name} could not be put in {}", self::name(dir))),
        }
    }
    bail!("{} has too many items named {name}", self::name(dir))
}

fn item_name(item: &Path) -> Result<&str> {
    item.file_name().and_then(|name| name.to_str()).with_context(|| format!("{} has no usable name", item.display()))
}

fn is_folder(item: &Path) -> io::Result<bool> {
    Ok(fs::symlink_metadata(item)?.is_dir())
}

/// Plain folders are numbered at the end, packages before their extension.
fn numbers_at_end(item: &Path) -> io::Result<bool> {
    Ok(is_folder(item)? && !file_meta::is_package(item))
}

/// A folder cannot go inside itself.
fn check_target(item: &Path, dir: &Path) -> Result<()> {
    let folder = is_folder(item).with_context(|| format!("{} is gone", name(item)))?;
    let real = dir.canonicalize().with_context(|| format!("{} is not available", name(dir)))?;
    if !real.is_dir() {
        bail!("{} is not a folder", name(dir));
    }
    if folder && real.starts_with(item.canonicalize()?) {
        bail!("{} cannot be put inside itself", name(item));
    }
    Ok(())
}

/// Moves an item into a folder, numbering its name when taken. Already there is a success.
pub fn move_into(item: &Path, dir: &Path) -> Result<PathBuf> {
    move_as(item, dir, item_name(item)?)
}

pub fn move_as(item: &Path, dir: &Path, name: &str) -> Result<PathBuf> {
    check_target(item, dir)?;
    let same_folder = item.parent().and_then(|parent| parent.canonicalize().ok()) == dir.canonicalize().ok();
    if same_folder && item_name(item)? == name {
        return Ok(item.to_owned());
    }
    let folder = numbers_at_end(item)?;
    let mut other_disk = false;
    let moved = place(dir, name, folder, |path| {
        file_meta::rename_new(item, path).or_else(|error| {
            if error.kind() != io::ErrorKind::CrossesDevices {
                return Err(error);
            }
            other_disk = true;
            Ok(())
        })
    })?;
    if !other_disk {
        return Ok(moved);
    }
    move_across(item, dir, name, &file_meta::trash)
}

/// Moves to another disk. The original goes to the Trash in one step, since deleting a folder item
/// by item could stop halfway. When that fails there is no copy either, so trying again later
/// cannot pile up copies.
fn move_across(item: &Path, dir: &Path, name: &str, trash: &dyn Fn(&Path) -> Result<PathBuf>) -> Result<PathBuf> {
    if file_meta::is_locked(&fs::symlink_metadata(item)?) {
        bail!("{} is locked", self::name(item));
    }
    let copy = copy_as(item, dir, name)?;
    match trash(item) {
        Ok(_) => Ok(copy),
        Err(error) => {
            file_meta::discard(&copy).with_context(|| format!("The unfinished copy {} stays", copy.display()))?;
            Err(error.context("The original could not be moved to the Trash, so nothing was moved"))
        }
    }
}

/// Copies an item into a folder, numbering its name when taken.
pub fn copy_into(item: &Path, dir: &Path) -> Result<PathBuf> {
    copy_as(item, dir, item_name(item)?)
}

pub fn copy_as(item: &Path, dir: &Path, name: &str) -> Result<PathBuf> {
    check_target(item, dir)?;
    let folder = numbers_at_end(item)?;
    // An interrupted copy must not look like a finished one, so it gets its name last.
    let partial = Partial::new(dir);
    file_meta::copy_item(item, &partial.0).with_context(|| format!("{} could not be copied", self::name(item)))?;
    file_meta::rename_copy(&partial.0, || place(dir, name, folder, |path| file_meta::rename_new(&partial.0, path)))
}

/// A hidden temporary item that disappears unless it was renamed.
pub struct Partial(pub PathBuf);

impl Partial {
    pub fn new(dir: &Path) -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        Self(dir.join(format!(".nitfix-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed))))
    }
}

impl Drop for Partial {
    fn drop(&mut self) {
        if let Err(error) = file_meta::discard(&self.0) {
            log::error(format_args!("{} could not be removed: {error:#}", self.0.display()));
        }
    }
}

/// Deletes for good. A link goes, its target stays.
pub fn remove(item: &Path) -> io::Result<()> {
    if is_folder(item)? { fs::remove_dir_all(item) } else { fs::remove_file(item) }
}

/// Handles every item even when some fail, then reports the failures together.
pub fn each<T>(items: &[PathBuf], mut work: impl FnMut(&Path) -> Result<T>) -> Result<Vec<T>> {
    let mut done = Vec::with_capacity(items.len());
    let mut failed = Vec::new();
    for item in items {
        match work(item) {
            Ok(value) => done.push(value),
            Err(error) => failed.push(format!("{}: {error:#}", name(item))),
        }
    }
    summarize(failed)?;
    Ok(done)
}

pub fn summarize(mut failed: Vec<String>) -> Result<()> {
    const SHOWN: usize = 5;
    if failed.is_empty() {
        return Ok(());
    }
    let more = failed.len().saturating_sub(SHOWN);
    failed.truncate(SHOWN);
    if more > 0 {
        failed.push(format!("and {more} more"));
    }
    bail!("{}", failed.join("\n"))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A folder that is removed after the test.
    pub struct Scratch(pub PathBuf);

    impl Scratch {
        pub fn new() -> Self {
            static COUNT: AtomicU32 = AtomicU32::new(0);
            let name = format!("nitfix-files-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
            let dir = std::env::temp_dir().canonicalize().expect("temp folder").join(name);
            fs::create_dir_all(&dir).expect("create folder");
            Self(dir)
        }

        pub fn file(&self, path: &str, content: &str) -> PathBuf {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().expect("parent")).expect("create folder");
            fs::write(&path, content).expect("write");
            path
        }

        pub fn folder(&self, path: &str) -> PathBuf {
            let path = self.0.join(path);
            fs::create_dir_all(&path).expect("create folder");
            path
        }

        /// Relative paths of everything inside, folders with a slash.
        pub fn list(&self) -> Vec<String> {
            fn walk(dir: &Path, root: &Path, all: &mut Vec<String>) {
                for entry in fs::read_dir(dir).expect("read folder") {
                    let path = entry.expect("entry").path();
                    let shown = path.strip_prefix(root).expect("inside").display().to_string();
                    if fs::symlink_metadata(&path).expect("metadata").is_dir() {
                        all.push(shown + "/");
                        walk(&path, root, all);
                    } else {
                        all.push(shown);
                    }
                }
            }
            let mut all = Vec::new();
            walk(&self.0, &self.0, &mut all);
            all.sort();
            all
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn numbers_go_before_the_extension() {
        assert_eq!(numbered("a.txt", 1, false), "a.txt");
        assert_eq!(numbered("a.txt", 2, false), "a 2.txt");
        assert_eq!(numbered("v1.2 notes", 2, false), "v1.2 notes 2");
        assert_eq!(numbered(".profile", 3, false), ".profile 3");
        assert_eq!(numbered("my.project", 2, true), "my.project 2");
        assert_eq!(numbered("ends.", 2, false), "ends. 2");
    }

    #[test]
    fn a_taken_name_is_numbered_and_the_old_file_stays() -> Result<()> {
        let scratch = Scratch::new();
        let item = scratch.file("from/a.txt", "new");
        scratch.file("to/a.txt", "old");
        scratch.file("to/a 2.txt", "older");
        let moved = move_into(&item, &scratch.0.join("to"))?;
        assert_eq!(moved, scratch.0.join("to/a 3.txt"));
        assert_eq!(fs::read_to_string(moved)?, "new");
        assert_eq!(fs::read_to_string(scratch.0.join("to/a.txt"))?, "old");
        assert!(!item.exists());
        Ok(())
    }

    #[test]
    fn copies_keep_the_source_and_leave_no_temporary_files() -> Result<()> {
        let scratch = Scratch::new();
        let item = scratch.file("a.txt", "x");
        copy_into(&item, &scratch.0)?;
        assert_eq!(scratch.list(), ["a 2.txt", "a.txt"]);
        Ok(())
    }

    #[test]
    fn locked_copies_arrive_locked_and_failed_ones_disappear() -> Result<()> {
        let scratch = Scratch::new();
        let inner = scratch.file("item/inner.txt", "x");
        let item = scratch.0.join("item");
        let locked = |path: &Path| fs::symlink_metadata(path).is_ok_and(|metadata| file_meta::is_locked(&metadata));
        for path in [&inner, &item] {
            file_meta::set_locked(path, true)?;
        }
        let to = scratch.folder("to");
        let copy = copy_into(&item, &to)?;
        assert_eq!(copy, to.join("item"));
        assert!(locked(&copy) && locked(&copy.join("inner.txt")));

        // A copy that never got its name goes away, locks and read-only folders included.
        let partial = Partial::new(&to);
        file_meta::copy_item(&item, &partial.0)?;
        file_meta::set_locked(&partial.0, false)?;
        fs::set_permissions(&partial.0, fs::Permissions::from_mode(0o500))?;
        drop(partial);
        assert_eq!(fs::read_dir(&to)?.count(), 1);

        assert!(locked(&item) && locked(&inner));
        file_meta::discard(&copy)?;
        file_meta::unlock_all(&item)?;
        Ok(())
    }

    #[test]
    fn a_move_to_another_disk_is_whole_or_not_at_all() -> Result<()> {
        let scratch = Scratch::new();
        let locked = scratch.file("from/item/locked.txt", "x");
        scratch.file("from/item/other.txt", "y");
        file_meta::set_locked(&locked, true)?;
        let (item, to, bin) = (scratch.0.join("from/item"), scratch.folder("to"), scratch.folder("bin"));
        let before = scratch.list();
        // The archive tries again every hour.
        for _ in 0..3 {
            assert!(move_across(&item, &to, "item", &|_| bail!("no Trash")).is_err());
            assert_eq!(scratch.list(), before);
        }
        file_meta::set_locked(&item, true)?;
        assert!(move_across(&item, &to, "item", &|_| bail!("must not be called")).is_err());
        file_meta::set_locked(&item, false)?;
        assert_eq!(scratch.list(), before);

        let trash = |path: &Path| {
            let binned = bin.join(item_name(path)?);
            fs::rename(path, &binned)?;
            Ok(binned)
        };
        assert_eq!(move_across(&item, &to, "item", &trash)?, to.join("item"));
        assert_eq!(
            scratch.list().join(" "),
            "bin/ bin/item/ bin/item/locked.txt bin/item/other.txt from/ to/ to/item/ to/item/locked.txt to/item/other.txt"
        );
        file_meta::unlock_all(&scratch.0)
    }

    #[test]
    fn moving_to_the_same_folder_changes_nothing() -> Result<()> {
        let scratch = Scratch::new();
        let item = scratch.file("a.txt", "x");
        assert_eq!(move_into(&item, &scratch.0)?, item);
        assert_eq!(scratch.list(), ["a.txt"]);
        Ok(())
    }

    #[test]
    fn a_folder_never_goes_inside_itself() {
        let scratch = Scratch::new();
        let outer = scratch.folder("outer/inner");
        let outer = outer.parent().expect("parent");
        assert!(move_into(outer, &outer.join("inner")).is_err());
        assert!(copy_into(outer, outer).is_err());
        std::os::unix::fs::symlink(outer.join("inner"), scratch.0.join("way in")).expect("link");
        assert!(move_into(outer, &scratch.0.join("way in")).is_err());
        assert_eq!(scratch.list(), ["outer/", "outer/inner/", "way in"]);
    }

    #[test]
    fn links_are_moved_copied_and_removed_as_links() -> Result<()> {
        let scratch = Scratch::new();
        let target = scratch.file("target/kept.txt", "x");
        let link = scratch.0.join("link");
        std::os::unix::fs::symlink(scratch.0.join("target"), &link)?;
        let to = scratch.folder("to");
        let copy = copy_into(&link, &to)?;
        assert!(fs::symlink_metadata(&copy)?.is_symlink());
        remove(&copy)?;
        remove(&move_into(&link, &to)?)?;
        assert!(target.exists());
        Ok(())
    }

    #[test]
    fn one_failure_does_not_stop_the_rest() {
        let scratch = Scratch::new();
        let items = [scratch.0.join("missing"), scratch.file("a.txt", "x")];
        let to = scratch.folder("to");
        let error = each(&items, |item| move_into(item, &to)).expect_err("one is missing");
        assert!(error.to_string().starts_with("missing: "));
        assert!(to.join("a.txt").exists());
    }

    #[test]
    fn many_failures_are_shortened() {
        let error = summarize((0..8).map(|index| index.to_string()).collect()).expect_err("failures");
        assert_eq!(error.to_string(), "0\n1\n2\n3\n4\nand 3 more");
    }
}
