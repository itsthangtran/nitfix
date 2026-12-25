//! Tells whether files have the same contents.

use crate::{
    files, jobs,
    tool::{Form, Look, Spec, Task, count, name, said},
};
use anyhow::{Context, Result, bail};
use nitfix_core::{Output, ipc::MenuEntry};
use nitfix_platform::{
    file_meta::{Digest, Hasher},
    log, panels,
};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

pub const IDENTICAL: Spec = Spec::new(identical_run).menu(identical_menu);
pub const WINDOW: Spec = Spec::new(window_run).menu(|look| {
    look.entry_if(look.paths.len() > 1 && look.all(|fact| fact.form == Form::File), "rectangle.on.rectangle")
});

/// Feeds a file to `each` in pieces.
pub fn read_pieces(path: &Path, mut each: impl FnMut(&[u8])) -> Result<()> {
    let mut file = File::open(path)?;
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(length) => each(&buffer[..length]),
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error.into()),
        }
    }
}

#[derive(Debug, Default, PartialEq)]
struct Groups {
    /// Files with equal contents, two or more each.
    same: Vec<Vec<PathBuf>>,
    unique: Vec<PathBuf>,
    /// File and reason.
    unreadable: Vec<(PathBuf, String)>,
}

/// Reads a file only when another one has the same size.
fn group(paths: &[PathBuf]) -> Groups {
    let mut groups = Groups::default();
    let mut sizes: BTreeMap<u64, Vec<&PathBuf>> = BTreeMap::new();
    for path in paths {
        match fs::metadata(path) {
            Ok(metadata) if metadata.is_file() => sizes.entry(metadata.len()).or_default().push(path),
            Ok(_) => groups.unreadable.push((path.clone(), "not a file".into())),
            Err(error) => groups.unreadable.push((path.clone(), error.to_string())),
        }
    }
    for (size, paths) in sizes.into_iter().rev() {
        if paths.len() == 1 {
            groups.unique.push(paths[0].clone());
            continue;
        }
        let mut contents: BTreeMap<Vec<u8>, Vec<PathBuf>> = BTreeMap::new();
        for path in paths {
            let mut hasher = Hasher::new(Digest::Sha256);
            match if size == 0 { Ok(()) } else { read_pieces(path, |piece| hasher.update(piece)) } {
                Ok(()) => contents.entry(hasher.finish()).or_default().push(path.clone()),
                Err(error) => groups.unreadable.push((path.clone(), error.to_string())),
            }
        }
        for mut paths in contents.into_values() {
            if paths.len() == 1 { groups.unique.append(&mut paths) } else { groups.same.push(paths) }
        }
    }
    groups
}

fn identical_menu(look: &Look) -> Vec<MenuEntry> {
    if look.paths.len() < 2 || !look.all(|fact| fact.form == Form::File) {
        return Vec::new();
    }
    let size = look.facts[0].metadata.len();
    let same_size = look.facts.iter().all(|fact| fact.metadata.len() == size);
    if same_size { vec![look.entry("equal.circle")] } else { vec![look.row("Not Identical", "notequal.circle")] }
}

fn verdict(paths: &[PathBuf]) -> Result<bool> {
    if paths.len() < 2 {
        bail!("Select two or more files first");
    }
    let groups = group(paths);
    files::summarize(groups.unreadable.iter().map(|(path, reason)| format!("{}: {reason}", name(path))).collect())?;
    Ok(groups.unique.is_empty() && groups.same.len() == 1)
}

fn identical_run(task: &Task) -> Result<Output> {
    let same = verdict(task.items()?)?;
    let text = if same { "Identical" } else { "Not identical" };
    let count = count(task.paths.len(), "file");
    let message = if same {
        format!("The contents of the {count} are the same.")
    } else {
        format!("The contents of the {count} differ.")
    };
    panels::alert(text, &message);
    Ok(said(text))
}

/// Files in the comparison window.
static COMPARED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn add(paths: &[PathBuf]) {
    let mut compared = COMPARED.lock().unwrap_or_else(PoisonError::into_inner);
    for path in paths {
        if !compared.contains(path) {
            compared.push(path.clone());
        }
    }
}

fn sections(groups: &Groups) -> Vec<(String, Vec<String>)> {
    let shown = |path: &PathBuf| path.display().to_string();
    let mut sections: Vec<_> = groups
        .same
        .iter()
        .map(|paths| (format!("Identical: {}", count(paths.len(), "file")), paths.iter().map(shown).collect()))
        .collect();
    if !groups.unique.is_empty() {
        sections.push((
            format!("Unique: {}", count(groups.unique.len(), "file")),
            groups.unique.iter().map(shown).collect(),
        ));
    }
    if !groups.unreadable.is_empty() {
        let rows = groups.unreadable.iter().map(|(path, reason)| format!("{}: {reason}", path.display())).collect();
        sections.push(("Could not be compared".to_owned(), rows));
    }
    if sections.is_empty() {
        sections.push(("No files yet".to_owned(), vec!["Add files to see which ones match.".to_owned()]));
    }
    sections
}

fn refresh(front: bool) {
    let paths = COMPARED.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let wait = format!("Comparing {}…", count(paths.len(), "file"));
    panels::show_comparison(vec![(wait, Vec::new())], front, changed);
    let groups = group(&paths);
    // A newer change shows its own result.
    if *COMPARED.lock().unwrap_or_else(PoisonError::into_inner) == paths {
        panels::show_comparison(sections(&groups), false, changed);
    }
}

fn changed(change: panels::Comparison) {
    match change {
        panels::Comparison::Added(paths) => add(&paths),
        panels::Comparison::Cleared => COMPARED.lock().unwrap_or_else(PoisonError::into_inner).clear(),
    }
    jobs::background(|| refresh(false));
}

fn window_run(task: &Task) -> Result<Output> {
    let paths = task.items().context("Nothing to compare")?;
    log::info(format_args!("comparing {} files", paths.len()));
    COMPARED.lock().unwrap_or_else(PoisonError::into_inner).clear();
    add(paths);
    refresh(true);
    Ok(Output::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::Scratch;

    #[test]
    fn files_are_grouped_by_content_and_not_by_name_or_size() {
        let scratch = Scratch::new();
        let same = [scratch.file("a", "content"), scratch.file("sub/b", "content")];
        let other = scratch.file("c", "contents");
        let near = scratch.file("d", "contenT");
        let folder = scratch.folder("e");
        let all = [same[0].clone(), other.clone(), near.clone(), same[1].clone(), folder.clone()];
        let groups = group(&all);
        assert_eq!(groups.same, [same.to_vec()]);
        assert_eq!(groups.unique, [other, near]);
        assert_eq!(groups.unreadable, [(folder, "not a file".to_owned())]);
    }

    #[test]
    fn empty_files_match_and_a_missing_file_is_no_verdict() -> Result<()> {
        let scratch = Scratch::new();
        let (a, b, c) = (scratch.file("a", ""), scratch.file("b", ""), scratch.file("c", "x"));
        assert!(verdict(&[a.clone(), b.clone()])?);
        assert!(!verdict(&[a.clone(), b, c])?);
        assert!(verdict(&[a.clone(), scratch.0.join("missing")]).is_err());
        assert!(verdict(&[a]).is_err());
        Ok(())
    }
}
