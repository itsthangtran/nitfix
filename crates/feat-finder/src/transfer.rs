//! Moves and copies items into a folder. Nothing is ever replaced: a taken name gets a number.

use crate::create::numbered;
use anyhow::{Context, Result, anyhow, bail};
use nitfix_platform::{file_meta, finder_events as events};
use std::{
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Move,
    Copy,
}

/// The file operations, so tests can fail them.
pub trait Disk {
    /// Fails with `CrossesDevices` for another volume and `AlreadyExists` for a taken name.
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    fn copy(&self, from: &Path, to: &Path) -> Result<()>;
    fn trash(&self, path: &Path) -> Result<()>;
}

pub struct Mac;

impl Disk for Mac {
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        events::rename_exclusive(from, to)
    }

    fn copy(&self, from: &Path, to: &Path) -> Result<()> {
        events::copy_item(from, to)
    }

    fn trash(&self, path: &Path) -> Result<()> {
        events::trash_item(path)
    }
}

#[derive(Debug, Default)]
pub struct Report {
    pub done: Vec<PathBuf>,
    /// One sentence for each item that failed.
    pub failed: Vec<String>,
}

pub fn transfer(disk: &dyn Disk, items: &[PathBuf], folder: &Path, mode: Mode) -> Report {
    let mut report = Report::default();
    for item in items {
        match place(disk, item, folder, mode) {
            Ok(path) => report.done.push(path),
            Err(problem) => {
                let name = item.file_name().unwrap_or(item.as_os_str()).to_string_lossy();
                report.failed.push(format!("{name}: {problem:#}"));
            }
        }
    }
    report
}

/// Splits a name so a number can go before the extension. A dot in a folder name is part of the
/// name unless it looks like a package, as in `Notes.app`.
fn split_name(name: &str, folder: bool) -> (&str, &str) {
    match name.rsplit_once('.') {
        Some((stem, extension))
            if !stem.is_empty()
                && !extension.is_empty()
                && !(folder && extension.contains(|letter: char| !letter.is_ascii_alphabetic())) =>
        {
            (stem, extension)
        }
        _ => (name, ""),
    }
}

/// Renames to the first free name in `folder`.
fn settle(disk: &dyn Disk, from: &Path, folder: &Path, name: &str, is_folder: bool) -> io::Result<PathBuf> {
    let (stem, extension) = split_name(name, is_folder);
    for number in 1.. {
        let target = folder.join(numbered(stem, extension, number));
        match disk.rename(from, &target) {
            Ok(()) => return Ok(target),
            Err(taken) if taken.kind() == ErrorKind::AlreadyExists => {}
            Err(problem) => return Err(problem),
        }
    }
    unreachable!("the numbers do not run out")
}

fn place(disk: &dyn Disk, item: &Path, folder: &Path, mode: Mode) -> Result<PathBuf> {
    let data = item.symlink_metadata().context("The item no longer exists")?;
    let folder = fs::canonicalize(folder).context("The destination no longer exists")?;
    if !folder.is_dir() {
        bail!("The destination is not a folder");
    }
    let name = item.file_name().and_then(|name| name.to_str()).ok_or_else(|| anyhow!("The item has no usable name"))?;
    let parent = fs::canonicalize(item.parent().unwrap_or(Path::new("/")))?;
    // The item itself may be a link, which moves as a link, so only its folder is resolved.
    if data.is_dir() && folder.starts_with(parent.join(name)) {
        bail!("A folder cannot go inside itself");
    }
    if mode == Mode::Move {
        if parent == folder {
            return Ok(item.into());
        }
        match settle(disk, item, &folder, name, data.is_dir()) {
            Ok(path) => return Ok(path),
            Err(problem) if problem.kind() == ErrorKind::CrossesDevices => {}
            Err(problem) => return Err(problem.into()),
        }
    }
    let copied = copy(disk, item, &folder, name, data.is_dir())?;
    if mode == Mode::Move {
        disk.trash(item).context("Copied, but the original could not be moved to the Trash")?;
    }
    Ok(copied)
}

/// Copies under a hidden name first, so an interrupted copy never looks finished.
fn copy(disk: &dyn Disk, item: &Path, folder: &Path, name: &str, is_folder: bool) -> Result<PathBuf> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let draft = folder.join(format!(".nitfix-copy-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
    let result = disk
        .copy(item, &draft)
        .and_then(|()| file_meta::rename_copy(&draft, || Ok(settle(disk, &draft, folder, name, is_folder)?)));
    if result.is_err() {
        file_meta::discard(&draft).context("The unfinished copy could not be removed")?;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::create::tests::Scratch;
    use std::os::unix::fs::symlink;

    /// Works in the scratch folder. `far` acts like another volume.
    struct Fake {
        far: PathBuf,
        copy_fails: bool,
        trash_fails: bool,
        bin: PathBuf,
    }

    impl Fake {
        fn new(dir: &Scratch) -> Self {
            let bin = dir.0.join("bin");
            fs::create_dir_all(&bin).unwrap();
            Self { far: dir.0.join("far"), copy_fails: false, trash_fails: false, bin }
        }
    }

    impl Disk for Fake {
        fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
            if from.starts_with(&self.far) != to.starts_with(&self.far) {
                return Err(ErrorKind::CrossesDevices.into());
            }
            Mac.rename(from, to)
        }

        fn copy(&self, from: &Path, to: &Path) -> Result<()> {
            if self.copy_fails {
                fs::create_dir(to)?;
                fs::write(to.join("half"), "")?;
                bail!("disk full");
            }
            Mac.copy(from, to)
        }

        fn trash(&self, path: &Path) -> Result<()> {
            if self.trash_fails {
                bail!("no permission");
            }
            Ok(fs::rename(path, self.bin.join(path.file_name().unwrap()))?)
        }
    }

    fn folders(dir: &Scratch) -> (PathBuf, PathBuf, PathBuf) {
        let made = ["from", "near", "far"].map(|name| dir.0.join(name));
        made.iter().for_each(|path| fs::create_dir_all(path).unwrap());
        made.into()
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> =
            fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    #[test]
    fn taken_names_are_numbered_and_never_replaced() {
        let dir = Scratch::new();
        let (from, near, far) = folders(&dir);
        for folder in [&near, &far] {
            fs::write(folder.join("a.txt"), "old").unwrap();
            fs::write(from.join("a.txt"), "new").unwrap();
            let report = transfer(&Fake::new(&dir), &[from.join("a.txt")], folder, Mode::Move);
            assert_eq!(report.done, [folder.join("a 2.txt")]);
            assert_eq!(fs::read(folder.join("a.txt")).unwrap(), b"old");
            assert_eq!(fs::read(folder.join("a 2.txt")).unwrap(), b"new");
            assert!(!from.join("a.txt").exists());
            assert_eq!(names(folder), ["a 2.txt", "a.txt"]);
        }
        assert_eq!(names(&dir.0.join("bin")), ["a.txt"]);
    }

    #[test]
    fn packages_and_links_arrive_whole() {
        let dir = Scratch::new();
        let (from, near, far) = folders(&dir);
        let package = from.join("Notes.app");
        fs::create_dir_all(package.join("Contents")).unwrap();
        fs::write(package.join("Contents/Info.plist"), "x").unwrap();
        symlink("/nitfix-missing", from.join("link")).unwrap();
        fs::create_dir(far.join("Notes.app")).unwrap();
        let items = [package, from.join("link")];
        for folder in [&near, &far] {
            let report = transfer(&Fake::new(&dir), &items, folder, Mode::Copy);
            assert!(report.failed.is_empty(), "{report:?}");
            assert_eq!(fs::read_link(folder.join("link")).unwrap(), Path::new("/nitfix-missing"));
        }
        assert!(near.join("Notes.app/Contents/Info.plist").exists());
        assert!(far.join("Notes 2.app/Contents/Info.plist").exists());
        assert!(names(&far.join("Notes.app")).is_empty());
        assert_eq!(names(&from), ["Notes.app", "link"]);
    }

    #[test]
    fn locked_items_are_copied_with_their_locks_and_no_leftovers() {
        let dir = Scratch::new();
        let (from, near, _) = folders(&dir);
        let item = from.join("item");
        fs::create_dir(&item).unwrap();
        fs::write(item.join("inner"), "x").unwrap();
        for path in [item.join("inner"), item.clone()] {
            file_meta::set_locked(&path, true).unwrap();
        }
        let report = transfer(&Mac, std::slice::from_ref(&item), &near, Mode::Copy);
        let refused = transfer(&Unnamed, std::slice::from_ref(&item), &near, Mode::Copy);
        file_meta::unlock_all(&item).unwrap();
        assert!(report.failed.is_empty(), "{report:?}");
        assert_eq!(refused.failed.len(), 1);
        assert_eq!(names(&near), ["item"]);
        for path in [near.join("item"), near.join("item/inner")] {
            assert!(file_meta::is_locked(&path.symlink_metadata().unwrap()));
        }
        file_meta::unlock_all(&near).unwrap();
    }

    /// Copies, but refuses every name.
    struct Unnamed;

    impl Disk for Unnamed {
        fn rename(&self, _: &Path, _: &Path) -> io::Result<()> {
            Err(ErrorKind::PermissionDenied.into())
        }

        fn copy(&self, from: &Path, to: &Path) -> Result<()> {
            Mac.copy(from, to)
        }

        fn trash(&self, _: &Path) -> Result<()> {
            bail!("must not be called")
        }
    }

    #[test]
    fn a_link_to_a_folder_moves_as_a_link() {
        let dir = Scratch::new();
        let (from, near, far) = folders(&dir);
        symlink(&near, from.join("shortcut")).unwrap();
        // The link points at the destination, which is not the same as being inside it.
        let report = transfer(&Fake::new(&dir), &[from.join("shortcut")], &near, Mode::Move);
        assert_eq!(report.done, [near.join("shortcut")]);
        let report = transfer(&Fake::new(&dir), &[near.join("shortcut")], &far, Mode::Move);
        assert_eq!(fs::read_link(&report.done[0]).unwrap(), near);
        assert!(near.is_dir());
    }

    #[test]
    fn a_failed_copy_leaves_the_original_and_no_leftovers() {
        let dir = Scratch::new();
        let (from, _, far) = folders(&dir);
        fs::write(from.join("a"), "1").unwrap();
        fs::write(from.join("b"), "2").unwrap();
        let disk = Fake { copy_fails: true, ..Fake::new(&dir) };
        let report = transfer(&disk, &[from.join("a"), from.join("gone"), from.join("b")], &far, Mode::Move);
        assert_eq!((report.done.len(), report.failed.len()), (0, 3));
        assert!(names(&far).is_empty());
        assert_eq!(names(&from), ["a", "b"]);
    }

    #[test]
    fn an_original_that_cannot_be_trashed_is_reported_and_kept() {
        let dir = Scratch::new();
        let (from, _, far) = folders(&dir);
        fs::write(from.join("a"), "1").unwrap();
        let disk = Fake { trash_fails: true, ..Fake::new(&dir) };
        let report = transfer(&disk, &[from.join("a")], &far, Mode::Move);
        assert!(report.failed[0].contains("Trash"), "{report:?}");
        assert!(from.join("a").exists() && far.join("a").exists());
    }

    #[test]
    fn folders_stay_out_of_themselves() {
        let dir = Scratch::new();
        let (from, near, _) = folders(&dir);
        let inner = from.join("inner");
        fs::create_dir(&inner).unwrap();
        for mode in [Mode::Move, Mode::Copy] {
            assert_eq!(transfer(&Mac, std::slice::from_ref(&from), &inner, mode).failed.len(), 1);
            assert_eq!(transfer(&Mac, std::slice::from_ref(&from), &from, mode).failed.len(), 1);
        }
        // Moving to where it already is changes nothing; copying there makes a second one.
        assert_eq!(transfer(&Mac, std::slice::from_ref(&inner), &from, Mode::Move).done, std::slice::from_ref(&inner));
        assert_eq!(transfer(&Mac, std::slice::from_ref(&inner), &from, Mode::Copy).done, [from.join("inner 2")]);
        // A sibling that shares the start of the name is a different folder.
        fs::create_dir(dir.0.join("from-old")).unwrap();
        assert_eq!(transfer(&Mac, &[dir.0.join("from-old")], &near, Mode::Move).done.len(), 1);
    }

    #[test]
    fn numbers_go_before_real_extensions_only() {
        assert_eq!(split_name("a.tar.gz", false), ("a.tar", "gz"));
        assert_eq!(split_name(".env", false), (".env", ""));
        assert_eq!(split_name("v1.2", true), ("v1.2", ""));
        assert_eq!(split_name("Notes.app", true), ("Notes", "app"));
        assert_eq!(split_name("trailing.", false), ("trailing.", ""));
    }
}
