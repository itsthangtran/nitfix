//! Opens folders in the terminal app in use.

use crate::finder::{
    in_background,
    menu::{self, Item, entry, is_folder, targets},
};
use anyhow::{Context, Result, bail};
use nitfix_core::{FeatureId, Invocation, ipc::MenuEntry};
use nitfix_platform::{apps, process};
use serde_json::Value;
use std::{ffi::OsStr, path::PathBuf, time::Duration};

pub const ITEM: Item = Item { id: FeatureId::FinderMenuOpenInTerminal, entries, run, options: Vec::new };

struct Terminal {
    name: &'static str,
    bundles: &'static [&'static str],
    /// A new instance gets these arguments, then the folder. `None` opens the folder like a document.
    arguments: Option<&'static [&'static str]>,
}

/// Apple's Terminal is last, so an app the user installed wins.
const TERMINALS: [Terminal; 10] = {
    const fn terminal(
        name: &'static str,
        bundles: &'static [&'static str],
        arguments: Option<&'static [&'static str]>,
    ) -> Terminal {
        Terminal { name, bundles, arguments }
    }
    [
        terminal("iTerm", &["com.googlecode.iterm2"], None),
        terminal("Ghostty", &["com.mitchellh.ghostty"], None),
        terminal("kitty", &["net.kovidgoyal.kitty"], Some(&["--directory"])),
        terminal("WezTerm", &["com.github.wez.wezterm"], Some(&["start", "--cwd"])),
        terminal("Alacritty", &["org.alacritty", "io.alacritty"], Some(&["--working-directory"])),
        terminal("Warp", &["dev.warp.Warp-Stable"], None),
        terminal("Prompt", &["com.panic.prompt.3", "com.panic.Prompt"], None),
        terminal("Kaku", &["fun.tw93.kaku"], Some(&["start", "--cwd"])),
        terminal("cmux", &["com.cmuxterm.app"], None),
        terminal("Terminal", &["com.apple.Terminal"], None),
    ]
};

/// The first that runs, else the first installed.
fn pick(running: &[PathBuf], locate: impl Fn(&Terminal) -> Option<PathBuf>) -> Option<(&'static Terminal, PathBuf)> {
    let mut installed: Vec<_> = TERMINALS.iter().filter_map(|terminal| Some((terminal, locate(terminal)?))).collect();
    let at = installed.iter().position(|(_, app)| running.contains(app)).unwrap_or(0);
    (at < installed.len()).then(|| installed.swap_remove(at))
}

fn terminal() -> Option<(&'static Terminal, PathBuf)> {
    let running: Vec<PathBuf> = apps::running().into_iter().filter_map(|app| app.path).collect();
    pick(&running, |terminal| terminal.bundles.iter().find_map(|bundle| apps::locate(bundle)))
}

fn entries(invocation: &Invocation, _options: &Value) -> Vec<MenuEntry> {
    if targets(invocation).is_empty() || !invocation.paths.iter().all(|path| is_folder(path)) {
        return Vec::new();
    }
    terminal()
        .map(|(terminal, _)| {
            entry(FeatureId::FinderMenuOpenInTerminal, format!("Open in {}", terminal.name), "terminal")
        })
        .into_iter()
        .collect()
}

fn run(invocation: &Invocation) -> Result<()> {
    let folders = menu::chosen(invocation)?.to_vec();
    in_background(FeatureId::FinderMenuOpenInTerminal, move || {
        let (terminal, app) = terminal().context("No terminal app was found")?;
        if !folders.iter().all(|folder| folder.is_dir()) {
            bail!("Select folders only");
        }
        for folder in &folders {
            let mut args: Vec<&OsStr> = Vec::new();
            if let Some(arguments) = terminal.arguments {
                args.extend(["-n".as_ref(), "-a".as_ref(), app.as_os_str(), "--args".as_ref()]);
                args.extend(arguments.iter().map(OsStr::new));
            } else {
                args.extend(["-a".as_ref(), app.as_os_str()]);
            }
            args.push(folder.as_os_str());
            process::run("/usr/bin/open", &args, Duration::from_secs(30))?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_running_terminal_wins_over_the_first_installed_one() {
        let installed = |terminal: &Terminal| {
            ["Ghostty", "Warp", "Terminal"].contains(&terminal.name).then(|| terminal.name.into())
        };
        let name = |running: &[PathBuf]| pick(running, installed).map(|(terminal, _)| terminal.name);
        assert_eq!(name(&["Finder".into(), "Terminal".into()]), Some("Terminal"));
        assert_eq!(name(&["Warp".into()]), Some("Warp"));
        assert_eq!(name(&["kitty".into()]), Some("Ghostty"));
        assert!(pick(&[], |_| None).is_none());
    }
}
