//! Makes new files without ever replacing one, and shows them in Finder.

use crate::ctx::poll;
use anyhow::{Context, Result};
use nitfix_platform::finder_events as events;
use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    time::Duration,
};

/// `stem.ext`, `stem 2.ext`, `stem 3.ext` and so on.
pub fn numbered(stem: &str, extension: &str, number: u32) -> String {
    let count = if number < 2 { String::new() } else { format!(" {number}") };
    let dot = if extension.is_empty() { "" } else { "." };
    format!("{stem}{count}{dot}{extension}")
}

/// What an extension field may hold: no leading dots, no path separators.
pub fn clean_extension(text: &str) -> String {
    text.trim().trim_start_matches('.').chars().filter(|letter| !matches!(letter, '/' | ':' | '\0')).collect()
}

pub fn new_file(folder: &Path, stem: &str, extension: &str, bytes: &[u8]) -> Result<PathBuf> {
    for number in 1.. {
        let path = folder.join(numbered(stem, extension, number));
        let mut file = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => file,
            Err(taken) if taken.kind() == ErrorKind::AlreadyExists => continue,
            Err(problem) => {
                return Err(problem).with_context(|| format!("No file could be created in {}", folder.display()));
            }
        };
        if let Err(problem) = file.write_all(bytes) {
            drop(file);
            fs::remove_file(&path)?;
            return Err(problem).context("The file could not be written");
        }
        return Ok(path);
    }
    unreachable!("the numbers do not run out")
}

/// Selects a file Finder may not have noticed yet. False when it never shows up there.
pub fn show(path: &Path) -> bool {
    let wanted = [path.to_path_buf()];
    let shown =
        || events::select(&wanted).is_ok() && events::selection().is_ok_and(|found| same_files(&found, &wanted));
    poll(Duration::from_secs(4), || shown().then_some(())).is_some()
}

/// Finder reports `/private/tmp` for `/tmp`, so spelling is not enough.
fn same_files(a: &[PathBuf], b: &[PathBuf]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| a == b || fs::canonicalize(a).ok().is_some_and(|a| Some(a) == fs::canonicalize(b).ok()))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    pub struct Scratch(pub PathBuf);

    impl Scratch {
        pub fn new() -> Self {
            static COUNT: AtomicU32 = AtomicU32::new(0);
            let name = format!("nitfix-finder-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
            let dir = std::env::temp_dir().join(name);
            fs::create_dir_all(&dir).unwrap();
            Self(dir.canonicalize().unwrap())
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn taken_names_are_counted_up_and_kept() {
        let dir = Scratch::new();
        fs::write(dir.0.join("untitled.txt"), "mine").unwrap();
        // A dangling link takes the name too.
        std::os::unix::fs::symlink("/nitfix-missing", dir.0.join("untitled 2.txt")).unwrap();
        let path = new_file(&dir.0, "untitled", "txt", b"new").unwrap();
        assert_eq!(path, dir.0.join("untitled 3.txt"));
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(fs::read(dir.0.join("untitled.txt")).unwrap(), b"mine");
        assert_eq!(new_file(&dir.0, "untitled", "", b"").unwrap(), dir.0.join("untitled"));
        assert!(new_file(&dir.0.join("missing"), "a", "", b"").is_err());
    }

    #[test]
    fn extensions_lose_dots_and_separators() {
        assert_eq!(clean_extension(" .md "), "md");
        assert_eq!(clean_extension("../x"), "x");
        assert_eq!(clean_extension("tar.gz"), "tar.gz");
        assert_eq!(clean_extension("..."), "");
    }
}
