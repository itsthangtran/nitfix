//! File types by extension, and a look at the first bytes for text.

use crate::tool::{Fact, Form};
use std::{fs::File, io::Read, path::Path};

const IMAGES: &[&str] = &[
    "png", "jpg", "jpeg", "jpe", "heic", "heif", "gif", "tif", "tiff", "bmp", "webp", "jxl", "avif", "jp2", "ico",
    "icns", "psd", "dng", "cr2", "cr3", "nef", "arw", "raf", "orf", "rw2",
];
const VIDEOS: &[&str] =
    &["mp4", "mov", "m4v", "mkv", "webm", "avi", "mpg", "mpeg", "wmv", "flv", "3gp", "3g2", "mts", "m2ts"];
const AUDIO: &[&str] =
    &["mp3", "m4a", "aac", "wav", "aif", "aiff", "flac", "ogg", "oga", "opus", "caf", "wma", "m4b", "mid", "midi"];
const ARCHIVES: &[&str] = &["zip", "gz", "tgz", "bz2", "xz", "7z", "rar", "tar", "dmg", "pkg", "iso", "xip"];
/// Documents the system can lay out as formatted text.
const RICH: &[&str] = &["rtf", "doc", "docx", "odt", "html", "htm", "webarchive"];
const CODE_EDITORS: &[&str] = &[
    "com.microsoft.VSCode",
    "com.microsoft.VSCodeInsiders",
    "com.vscodium",
    "com.todesktop.230313mzl4w4u92",
    "com.exafunction.windsurf",
    "dev.zed.Zed",
    "com.sublimetext.4",
    "com.sublimetext.3",
    "com.panic.Nova",
    "com.barebones.bbedit",
    "com.macromates.TextMate",
    "com.coteditor.CotEditor",
    "com.github.atom",
    "com.jetbrains.intellij",
    "com.jetbrains.intellij.ce",
    "com.jetbrains.WebStorm",
    "com.jetbrains.pycharm",
    "com.jetbrains.pycharm.ce",
    "com.jetbrains.PhpStorm",
    "com.jetbrains.rubymine",
    "com.jetbrains.goland",
    "com.jetbrains.CLion",
    "com.jetbrains.rustrover",
    "com.jetbrains.fleet",
    "org.vim.MacVim",
    "com.neovide.neovide",
    "org.gnu.Emacs",
    "com.apple.dt.Xcode",
];

pub fn is_image(extension: &str) -> bool {
    IMAGES.contains(&extension)
}

pub fn is_video(extension: &str) -> bool {
    VIDEOS.contains(&extension)
}

pub fn is_audio(extension: &str) -> bool {
    AUDIO.contains(&extension)
}

pub fn is_archive(extension: &str) -> bool {
    ARCHIVES.contains(&extension)
}

pub fn is_rich(extension: &str) -> bool {
    RICH.contains(&extension)
}

/// Images whose metadata can be removed.
pub fn is_strippable(extension: &str) -> bool {
    matches!(extension, "jpg" | "jpeg" | "jpe" | "jxl" | "heic" | "heif" | "png" | "tif" | "tiff")
}

pub fn code_editors() -> &'static [&'static str] {
    CODE_EDITORS
}

/// Whether the file reads as plain text.
pub fn is_text(fact: &Fact) -> bool {
    let known_binary = is_image(&fact.extension)
        || is_video(&fact.extension)
        || is_audio(&fact.extension)
        || is_archive(&fact.extension);
    fact.form == Form::File
        && !known_binary
        && fact.extension != "pdf"
        && !is_rich_binary(&fact.extension)
        && starts_as_text(&fact.path)
}

fn is_rich_binary(extension: &str) -> bool {
    is_rich(extension) && !matches!(extension, "html" | "htm")
}

fn starts_as_text(path: &Path) -> bool {
    let mut head = [0u8; 4096];
    let Ok(length) = File::open(path).and_then(|mut file| file.read(&mut head)) else { return false };
    looks_like_text(&head[..length])
}

pub fn looks_like_text(head: &[u8]) -> bool {
    if head.starts_with(b"%PDF") || head.starts_with(b"{\\rtf") {
        return false;
    }
    if head.starts_with(&[0xFF, 0xFE]) || head.starts_with(&[0xFE, 0xFF]) {
        return true;
    }
    // Old text files use other encodings, but text never holds these control characters.
    !head.iter().any(|byte| matches!(byte, 0..=8 | 14..=26 | 28..=31))
}

/// Reads UTF-8, UTF-16 with a mark, or else Latin-1.
pub fn decode(bytes: Vec<u8>) -> String {
    let wide = |read: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes[2..].as_chunks().0.iter().map(|pair| read(*pair)).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes.get(..2) {
        Some([0xFF, 0xFE]) => return wide(u16::from_le_bytes),
        Some([0xFE, 0xFF]) => return wide(u16::from_be_bytes),
        _ => {}
    }
    match String::from_utf8(bytes) {
        Ok(text) => text.strip_prefix('\u{feff}').map(str::to_owned).unwrap_or(text),
        Err(error) => error.into_bytes().into_iter().map(char::from).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_told_from_binary_data() {
        assert!(looks_like_text("naïve\ttext\r\n".as_bytes()));
        assert!(looks_like_text(b"caf\xe9"));
        assert!(looks_like_text(b""));
        assert!(!looks_like_text(b"PK\x03\x04"));
        assert!(!looks_like_text(b"%PDF-1.7"));
        assert!(!looks_like_text(b"{\\rtf1"));
    }

    #[test]
    fn common_encodings_are_read() {
        assert_eq!(decode("\u{feff}é".as_bytes().to_vec()), "é");
        assert_eq!(decode(vec![0xFF, 0xFE, b'a', 0, 0x3D, 0xD8, 0x00, 0xDE]), "a😀");
        assert_eq!(decode(vec![b'c', 0xE9]), "cé");
        assert_eq!(decode(Vec::new()), "");
    }
}
