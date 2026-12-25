//! Only `nitfix-platform` may call Apple APIs, and the app has one event tap.

use crate::process::{Package, Workspace};
use anyhow::{Context, Result, bail};
use std::{fs, path::Path};

const PLATFORM: &str = "nitfix-platform";
/// The C functions and their names in the objc2 bindings.
const TAP_CALLS: [&str; 6] = [
    "CGEventTapCreate",
    "CGEventTapCreateForPid",
    "CGEventTapCreateForPSN",
    "tap_create",
    "tap_create_for_pid",
    "tap_create_for_psn",
];

pub fn check(workspace: &Workspace) -> Result<()> {
    let mut problems = Vec::new();
    let mut taps = Vec::new();
    for package in &workspace.packages {
        problems.extend(forbidden_dependencies(package));
        let folder = package
            .manifest_path
            .parent()
            .context("manifest has no folder")?;
        visit(folder, &mut |path| {
            let code = code_only(&fs::read_to_string(path)?);
            let shown = path
                .strip_prefix(&workspace.root)
                .unwrap_or(path)
                .display()
                .to_string();
            if package.name != PLATFORM && words(&code).any(|(_, word)| word == "unsafe") {
                problems.push(format!("{shown} contains unsafe code"));
            }
            taps.extend(std::iter::repeat_n(shown, tap_calls(&code)));
            Ok(())
        })?;
    }
    if taps.len() > 1 {
        problems.push(format!(
            "more than one event tap is created: {}",
            taps.join(", ")
        ));
    }
    if !problems.is_empty() {
        bail!("{}", problems.join("\n"));
    }
    println!("boundaries hold for {} crates", workspace.packages.len());
    Ok(())
}

fn forbidden_dependencies(package: &Package) -> Vec<String> {
    if package.name == PLATFORM {
        return Vec::new();
    }
    package
        .dependencies
        .iter()
        .map(|dependency| dependency.name.as_str())
        .filter(|name| name.starts_with("objc2") || name.starts_with("core-") || *name == "libc")
        .map(|name| format!("{} depends on {name}; only {PLATFORM} may", package.name))
        .collect()
}

fn visit(folder: &Path, each: &mut dyn FnMut(&Path) -> Result<()>) -> Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            visit(&path, each)?;
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            each(&path)?;
        }
    }
    Ok(())
}

/// Identifiers, keywords and numbers with their byte offsets.
fn words(code: &str) -> impl Iterator<Item = (usize, &str)> {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut rest = 0;
    std::iter::from_fn(move || {
        let start = rest + code[rest..].find(is_word)?;
        rest = code[start..]
            .find(|c| !is_word(c))
            .map_or(code.len(), |length| start + length);
        Some((start, &code[start..rest]))
    })
}

/// Counts calls, not declarations or imports.
fn tap_calls(code: &str) -> usize {
    let mut previous = "";
    let mut count = 0;
    for (start, word) in words(code) {
        let called = code[start + word.len()..].trim_start().starts_with('(');
        if called && previous != "fn" && TAP_CALLS.contains(&word) {
            count += 1;
        }
        previous = word;
    }
    count
}

/// Blanks out comments, strings and character literals.
fn code_only(source: &str) -> String {
    let mut code = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(first) = rest.chars().next() {
        let in_word = code.ends_with(|c: char| c.is_alphanumeric() || c == '_');
        let skipped = match first {
            '/' if rest.starts_with("//") => rest.find('\n').unwrap_or(rest.len()),
            '/' if rest.starts_with("/*") => block_comment(rest),
            '"' => quoted(rest, '"'),
            'r' if !in_word => raw_string(rest).unwrap_or(0),
            'b' | 'c' if !in_word && rest[1..].starts_with('r') => {
                raw_string(&rest[1..]).map_or(0, |length| length + 1)
            }
            '\'' if is_char_literal(rest) => quoted(rest, '\''),
            _ => 0,
        };
        if skipped > 0 {
            code.push(' ');
            rest = &rest[skipped..];
        } else {
            code.push(first);
            rest = &rest[first.len_utf8()..];
        }
    }
    code
}

fn block_comment(text: &str) -> usize {
    let (mut depth, mut at) = (0, 0);
    while at < text.len() {
        let left = &text.as_bytes()[at..];
        if left.starts_with(b"/*") {
            depth += 1;
            at += 2;
        } else if left.starts_with(b"*/") {
            depth -= 1;
            at += 2;
            if depth == 0 {
                return at;
            }
        } else {
            at += 1;
        }
    }
    text.len()
}

fn quoted(text: &str, quote: char) -> usize {
    let mut escaped = false;
    for (at, c) in text.char_indices().skip(1) {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            _ if c == quote => return at + 1,
            _ => {}
        }
    }
    text.len()
}

fn raw_string(text: &str) -> Option<usize> {
    let hashes = text[1..].len() - text[1..].trim_start_matches('#').len();
    let body = 1 + hashes;
    if !text[body..].starts_with('"') {
        return None;
    }
    let end = format!("\"{}", "#".repeat(hashes));
    Some(
        text[body + 1..]
            .find(&end)
            .map_or(text.len(), |at| body + 1 + at + end.len()),
    )
}

/// Tells `'a'` from the lifetime `'a`.
fn is_char_literal(text: &str) -> bool {
    let mut chars = text.chars().skip(1);
    match chars.next() {
        Some('\\') => true,
        Some(_) => chars.next() == Some('\''),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::Dependency;

    fn has_unsafe(source: &str) -> bool {
        words(&code_only(source)).any(|(_, word)| word == "unsafe")
    }

    fn package(name: &str, dependencies: &[&str]) -> Package {
        Package {
            name: name.into(),
            version: String::new(),
            manifest_path: "Cargo.toml".into(),
            dependencies: dependencies
                .iter()
                .map(|name| Dependency {
                    name: (*name).into(),
                })
                .collect(),
        }
    }

    #[test]
    fn finds_unsafe_code() {
        assert!(has_unsafe("fn a() { unsafe { b() } }"));
        assert!(has_unsafe("let s = \"\\\"\"; unsafe {}"));
        assert!(has_unsafe("fn a<'a>(x: &'a str) { unsafe {} }"));
        assert!(has_unsafe("let c = '\"'; unsafe {}"));
        assert!(has_unsafe("let r = r#\"a\"b\"#; unsafe {}"));
        assert!(has_unsafe("/* a /* b */ */ unsafe fn c() {}"));
    }

    #[test]
    fn ignores_unsafe_outside_code() {
        assert!(!has_unsafe("// unsafe\n/* unsafe /* unsafe */ unsafe */"));
        assert!(!has_unsafe(
            "let a = \"unsafe\"; let b = r##\"x\"# unsafe\"##; let c = br\"unsafe\";"
        ));
        assert!(!has_unsafe("#![forbid(unsafe_code)] let not_unsafe = 1;"));
    }

    #[test]
    fn counts_tap_calls_only() {
        let source = "use x::CGEventTapCreate; extern \"C\" { fn CGEventTapCreate(a: u8); } // CGEventTapCreate()";
        assert_eq!(tap_calls(&code_only(source)), 0);
        assert_eq!(tap_calls("CGEventTapCreate(a); CGEvent::tap_create (b)"), 2);
    }

    #[test]
    fn only_the_platform_crate_may_use_apple_bindings() {
        let apple = [
            "objc2-app-kit",
            "core-foundation",
            "libc",
            "nitfix-core",
            "serde",
        ];
        assert_eq!(
            forbidden_dependencies(&package("feat-files", &apple)).len(),
            3
        );
        assert!(forbidden_dependencies(&package(PLATFORM, &apple)).is_empty());
    }
}
