//! Makes an empty text file and starts renaming it, from Option+N and from the Finder menu.

use crate::{
    ctx::{Ctx, FINDER, lock, tap},
    in_background,
    keys::{KeyFilter, Rule, give_back},
    menu::{Item, entry},
    view::{self, Focus},
};
use anyhow::{Context, Result, bail};
use nitfix_core::{Feature, FeatureId, FilterSlot, Host, Key, Mods, Signal};
use nitfix_platform::{apps, finder_events as events};
use std::{
    fs::{self, File},
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const RETURN: Key = Key(36);

pub const ITEM: Item = Item {
    id: FeatureId::FinderMenuNewTextFile,
    entries: |invocation, _| {
        let id = FeatureId::FinderMenuNewTextFile;
        let shown = invocation.paths.is_empty() && invocation.container.is_some();
        shown.then(|| entry(id, id.descriptor().title, "doc.badge.plus")).into_iter().collect()
    },
    run: |invocation| {
        let folder = invocation.container.clone().context("Click an empty area of a folder first")?;
        in_background(FeatureId::FinderMenuNewTextFile, move || create_in(&folder))
    },
    options: Vec::new,
};

pub struct NewFile {
    ctx: Arc<Ctx>,
}

impl NewFile {
    pub fn new(ctx: Arc<Ctx>) -> Self {
        Self { ctx }
    }
}

impl Feature for NewFile {
    fn id(&self) -> FeatureId {
        FeatureId::OptionNNewFile
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        self.ctx.acquire(self.id())?;
        let rule = Rule { letter: 'n', mods: Mods { option: true, ..Mods::default() }, name: "new" };
        let filter = KeyFilter::new(&self.ctx, vec![rule], host.poster(self.id()));
        host.add_filter(self.id(), FilterSlot::Normal, Box::new(filter));
        Ok(())
    }

    fn disable(&mut self, host: &dyn Host) -> Result<()> {
        host.remove_filters(self.id());
        self.ctx.release(self.id());
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, _host: &dyn Host) -> Result<()> {
        self.ctx.on_signal(signal);
        let Signal::Custom { data, .. } = signal else { return Ok(()) };
        if !self.ctx.live() {
            return give_back(data);
        }
        in_background(self.id(), || create_in(&events::insertion_folder()?))
    }
}

/// Makes the file, selects it and opens its name for editing.
fn create_in(folder: &Path) -> Result<()> {
    // Two at once would take the selection from each other.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = lock(&ONE);
    let path = empty_file(folder)?;
    if !select(&path) {
        bail!("The file was created, but Finder did not select it");
    }
    events::activate()?;
    for _ in 0..3 {
        match poll(Duration::from_secs(1), ready_to_rename) {
            Some(Focus::Text) => return Ok(()),
            Some(_) => tap(RETURN, Mods::default()),
            None => continue,
        }
        if poll(Duration::from_secs(1), || (view::focus() == Focus::Text).then_some(())).is_some() {
            return Ok(());
        }
    }
    bail!("The file was created, but Finder did not start renaming it")
}

/// `None` while Return would go to another app or a dialog.
fn ready_to_rename() -> Option<Focus> {
    if apps::frontmost()?.bundle != FINDER || view::launcher_open() {
        return None;
    }
    Some(view::focus()).filter(|focus| matches!(focus, Focus::Files | Focus::Window | Focus::Text))
}

/// `untitled.txt`, `untitled 2.txt` and so on, never replacing a file.
fn empty_file(folder: &Path) -> Result<PathBuf> {
    let mut number = 1;
    loop {
        let name = if number == 1 { "untitled.txt".to_owned() } else { format!("untitled {number}.txt") };
        let path = folder.join(name);
        match File::create_new(&path) {
            Ok(_) => return Ok(path),
            Err(taken) if taken.kind() == ErrorKind::AlreadyExists => number += 1,
            Err(problem) => {
                return Err(problem).with_context(|| format!("No file could be created in {}", folder.display()));
            }
        }
    }
}

/// Selects a file Finder may not have noticed yet. False when it never shows up there.
fn select(path: &Path) -> bool {
    let wanted = [path.to_path_buf()];
    let selected = || {
        events::select(&wanted).ok()?;
        matches!(&events::selection().ok()?[..], [found] if same_file(found, path)).then_some(())
    };
    poll(Duration::from_secs(4), selected).is_some()
}

/// Finder reports `/private/tmp` for `/tmp`, so spelling is not enough.
fn same_file(a: &Path, b: &Path) -> bool {
    a == b || fs::canonicalize(a).is_ok_and(|a| fs::canonicalize(b).is_ok_and(|b| a == b))
}

/// Asks again until `ready` answers or the time is up.
fn poll<T>(limit: Duration, mut ready: impl FnMut() -> Option<T>) -> Option<T> {
    let end = Instant::now() + limit;
    loop {
        let found = ready();
        if found.is_some() || Instant::now() >= end {
            return found;
        }
        std::thread::sleep(Duration::from_millis(60));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Scratch;

    #[test]
    fn taken_names_are_counted_up_and_kept() {
        let dir = Scratch::new();
        fs::write(dir.0.join("untitled.txt"), "mine").unwrap();
        // A dangling link takes the name too.
        std::os::unix::fs::symlink("/nitfix-missing", dir.0.join("untitled 2.txt")).unwrap();
        let path = empty_file(&dir.0).unwrap();
        assert_eq!(path, dir.0.join("untitled 3.txt"));
        assert!(fs::read(&path).unwrap().is_empty());
        assert_eq!(fs::read(dir.0.join("untitled.txt")).unwrap(), b"mine");
        assert!(empty_file(&dir.0.join("missing")).is_err());
    }

    #[test]
    fn a_file_is_recognized_through_a_linked_folder() {
        let dir = Scratch::new();
        fs::create_dir(dir.0.join("real")).unwrap();
        std::os::unix::fs::symlink(dir.0.join("real"), dir.0.join("link")).unwrap();
        let path = empty_file(&dir.0.join("real")).unwrap();
        assert!(same_file(&path, &dir.0.join("link/untitled.txt")));
        assert!(!same_file(&path, &empty_file(&dir.0).unwrap()));
    }
}
