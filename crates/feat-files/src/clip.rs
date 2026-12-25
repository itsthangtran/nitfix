//! Items that put text on the clipboard, and Cut, Paste and Paste Here.

use crate::{
    compare::read_pieces,
    destinations, files, kinds,
    tool::{Form, Look, Spec, Task, count, made, name, option, said, text, with_arg},
};
use anyhow::{Context, Result, bail};
use nitfix_core::{Output, ipc::MenuEntry, settings::Control};
use nitfix_platform::{
    file_meta::{Digest, Hasher},
    panels, pasteboard, sharing,
};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

pub const PATH: Spec = Spec::new(|task| copy_lines(task, |path| Ok(path.display().to_string())))
    .menu(|look| look.entry_if(look.has_items() || look.container.is_some(), "doc.on.clipboard"));
pub const FILENAME: Spec = Spec::new(|task| copy_lines(task, |path| Ok(name(path)))).menu(|look| {
    let title = if look.paths.len() > 1 { "Copy Filenames" } else { "Copy Filename" };
    if look.has_items() { vec![look.row(title, "textformat")] } else { Vec::new() }
});
pub const FILE_URL: Spec = Spec::new(|task| copy_lines(task, sharing::file_url))
    .menu(|look| look.entry_if(look.has_items() || look.container.is_some(), "link"));
pub const MARKDOWN: Spec = Spec::new(|task| copy_lines(task, markdown_link))
    .menu(|look| look.entry_if(look.has_items() || look.container.is_some(), "link.badge.plus"));
pub const CONTENTS: Spec = Spec::new(contents_run)
    .menu(|look| look.entry_if(look.paths.len() <= 20 && look.all(kinds::is_text), "doc.plaintext"));
pub const CHECKSUM: Spec = Spec::new(checksum_run).menu(checksum_menu);
/// Services have no submenu, so the kind is an option.
pub const CHECKSUM_SERVICE: Spec = CHECKSUM.options(|_| {
    let choices = [("ask", "Ask each time")].into_iter().chain(CHECKSUMS.map(|(id, title, _)| (id, title)));
    let choices = choices.map(|(id, title)| (id.to_owned(), title.to_owned())).collect();
    vec![option("algorithm", "Checksum", Control::Choice { default: "ask".into(), choices })]
});
pub const CUT: Spec = Spec::new(cut_run).menu(|look| look.entry_if(look.has_items(), "scissors"));
pub const PASTE: Spec = Spec::new(|task| paste(&task.folder()?, true))
    .menu(|look| look.entry_if(look.folder().is_some() && pending().is_some(), "arrow.right.doc.on.clipboard"));
pub const PASTE_HERE: Spec = Spec::new(|task| paste(&task.place()?, false))
    .menu(|look| look.entry_if(look.has_items() && !pasteboard::paths().is_empty(), "doc.on.clipboard.fill"));

fn targets(task: &Task) -> Result<Vec<PathBuf>> {
    match &task.container {
        Some(folder) if task.paths.is_empty() => Ok(vec![folder.clone()]),
        _ => task.items().map(<[_]>::to_vec),
    }
}

fn copy_lines(task: &Task, line: fn(&Path) -> Result<String>) -> Result<Output> {
    let lines = targets(task)?.iter().map(|path| line(path)).collect::<Result<Vec<_>>>()?;
    copy(lines.join("\n"))
}

pub fn copy(text: String) -> Result<Output> {
    pasteboard::set_text(&text)?;
    Ok(said(text))
}

fn markdown_link(path: &Path) -> Result<String> {
    // Parentheses are legal in URLs but end a Markdown link early.
    let url = sharing::file_url(path)?.replace('(', "%28").replace(')', "%29");
    Ok(format!("[{}]({url})", escape_label(&name(path))))
}

fn escape_label(label: &str) -> String {
    let mut escaped = String::with_capacity(label.len());
    for character in label.chars() {
        if matches!(character, '[' | ']' | '\\' | '`' | '*' | '_' | '<') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

fn contents_run(task: &Task) -> Result<Output> {
    let texts = files::each(task.items()?, |path| {
        let bytes = fs::read(path)?;
        if !kinds::looks_like_text(&bytes[..bytes.len().min(4096)]) {
            bail!("not a text file");
        }
        Ok(kinds::decode(bytes))
    })?;
    copy(texts.join("\n"))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Checksum {
    Digest(Digest),
    Crc32,
}

const CHECKSUMS: [(&str, &str, Checksum); 6] = [
    ("sha-1", "SHA-1", Checksum::Digest(Digest::Sha1)),
    ("sha-256", "SHA-256", Checksum::Digest(Digest::Sha256)),
    ("sha-384", "SHA-384", Checksum::Digest(Digest::Sha384)),
    ("sha-512", "SHA-512", Checksum::Digest(Digest::Sha512)),
    ("md5", "MD5", Checksum::Digest(Digest::Md5)),
    ("crc32", "CRC32", Checksum::Crc32),
];

fn checksum_menu(look: &Look) -> Vec<MenuEntry> {
    if !look.all(|fact| fact.form == Form::File) {
        return Vec::new();
    }
    let rows = CHECKSUMS.map(|(id, title, _)| with_arg(look.row(title, "number"), json!({ "algorithm": id })));
    look.submenu("number.square", rows.into())
}

const CRC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut index = 0;
    while index < 256 {
        let mut value = index as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 == 1 { (value >> 1) ^ 0xEDB8_8320 } else { value >> 1 };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
};

fn checksum(path: &Path, kind: Checksum) -> Result<String> {
    match kind {
        Checksum::Digest(digest) => {
            let mut hasher = Hasher::new(digest);
            read_pieces(path, |piece| hasher.update(piece))?;
            Ok(hasher.finish().iter().map(|byte| format!("{byte:02x}")).collect())
        }
        Checksum::Crc32 => {
            let mut crc = u32::MAX;
            read_pieces(path, |piece| {
                for byte in piece {
                    crc = CRC_TABLE[usize::from(crc as u8 ^ byte)] ^ (crc >> 8);
                }
            })?;
            Ok(format!("{:08x}", !crc))
        }
    }
}

fn checksum_run(task: &Task) -> Result<Output> {
    let items = task.items()?;
    let wanted = task.arg("algorithm").or_else(|| text(&task.options, "algorithm")).filter(|id| *id != "ask");
    let kind = match wanted {
        Some(id) => {
            CHECKSUMS
                .iter()
                .find(|(known, ..)| *known == id)
                .with_context(|| format!("{id} is not a known checksum"))?
                .2
        }
        None => {
            let titles = CHECKSUMS.map(|(_, title, _)| title.to_owned());
            let message = format!("Choose the checksum to copy for {}.", count(items.len(), "file"));
            let Some(index) = panels::choose("Copy Checksum", &message, "Copy", &titles)? else {
                return Ok(Output::default());
            };
            CHECKSUMS[index].2
        }
    };
    let sums = files::each(items, |path| {
        if path.is_dir() {
            bail!("folders have no checksum");
        }
        Ok((checksum(path, kind)?, name(path)))
    })?;
    // Several files need their names, in the format `shasum` prints.
    copy(match &sums[..] {
        [(sum, _)] => sum.clone(),
        _ => sums.iter().map(|(sum, name)| format!("{sum}  {name}")).collect::<Vec<_>>().join("\n"),
    })
}

struct Cut {
    paths: Vec<PathBuf>,
    /// Clipboard state right after the cut. Copying anything else cancels it.
    change: i64,
}

static CUT_FILES: Mutex<Option<Cut>> = Mutex::new(None);

/// The files a paste would move, and the clipboard state of their cut.
fn pending() -> Option<(Vec<PathBuf>, i64)> {
    let cut = CUT_FILES.lock().unwrap_or_else(PoisonError::into_inner);
    cut.as_ref().filter(|cut| cut.change == pasteboard::change_count()).map(|cut| (cut.paths.clone(), cut.change))
}

/// Forgets the cut that was pasted. A move can take minutes, so what was cut or copied meanwhile
/// stays. Returns whether the clipboard still holds the moved files.
fn finish(cut: &mut Option<Cut>, pasted: i64, now: i64) -> bool {
    cut.take_if(|cut| cut.change == pasted);
    now == pasted
}

fn cut_run(task: &Task) -> Result<Output> {
    let paths = task.items()?.to_vec();
    pasteboard::set_paths(&paths)?;
    let cut = Cut { paths: paths.clone(), change: pasteboard::change_count() };
    *CUT_FILES.lock().unwrap_or_else(PoisonError::into_inner) = Some(cut);
    Ok(made(paths))
}

fn paste(to: &Path, only_cut: bool) -> Result<Output> {
    if let Some((paths, change)) = pending() {
        let moved = destinations::transfer(&paths, to, destinations::Way::Move)?;
        let mut cut = CUT_FILES.lock().unwrap_or_else(PoisonError::into_inner);
        if finish(&mut cut, change, pasteboard::change_count()) {
            // The clipboard still points at places that no longer exist.
            pasteboard::clear();
        }
        return Ok(made(moved));
    }
    let paths = pasteboard::paths();
    if only_cut || paths.is_empty() {
        bail!(if only_cut { "Cut some files first" } else { "There are no files on the clipboard" });
    }
    destinations::transfer(&paths, to, destinations::Way::Copy).map(made)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::Scratch;

    #[test]
    fn checksums_match_published_vectors() -> Result<()> {
        let scratch = Scratch::new();
        let file = scratch.file("a", "123456789");
        assert_eq!(checksum(&file, Checksum::Crc32)?, "cbf43926");
        assert_eq!(checksum(&file, Checksum::Digest(Digest::Md5))?, "25f9e794323b453885f5181f1b624d0b");
        assert_eq!(checksum(&scratch.file("empty", ""), Checksum::Crc32)?, "00000000");
        Ok(())
    }

    #[test]
    fn a_paste_keeps_what_was_copied_while_it_ran() {
        let cut = |change| Some(Cut { paths: Vec::new(), change });
        let mut same = cut(5);
        assert!(finish(&mut same, 5, 5) && same.is_none());
        let mut copied = cut(5);
        assert!(!finish(&mut copied, 5, 6) && copied.is_none());
        let mut newer = cut(6);
        assert!(!finish(&mut newer, 5, 6));
        assert_eq!(newer.map(|cut| cut.change), Some(6));
    }

    #[test]
    fn markdown_links_survive_brackets_and_spaces() -> Result<()> {
        assert_eq!(
            markdown_link(Path::new("/nitfix none/a [1] (b).txt"))?,
            r"[a \[1\] (b).txt](file:///nitfix%20none/a%20%5B1%5D%20%28b%29.txt)"
        );
        Ok(())
    }
}
