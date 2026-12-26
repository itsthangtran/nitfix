//! Hotkey text such as `cmd+shift+k`, for the command line and the shortcut recorder.

use anyhow::{Context, Result, bail};
use nitfix_core::{Key, Mods, settings::Hotkey};
use rune::Shortcut;

/// macOS virtual key code, accelerator name (shared with `rune::Shortcut`).
const KEYS: &[(u16, &str)] = &[
    (0, "a"),
    (1, "s"),
    (2, "d"),
    (3, "f"),
    (4, "h"),
    (5, "g"),
    (6, "z"),
    (7, "x"),
    (8, "c"),
    (9, "v"),
    (11, "b"),
    (12, "q"),
    (13, "w"),
    (14, "e"),
    (15, "r"),
    (16, "y"),
    (17, "t"),
    (18, "1"),
    (19, "2"),
    (20, "3"),
    (21, "4"),
    (22, "6"),
    (23, "5"),
    (24, "equal"),
    (25, "9"),
    (26, "7"),
    (27, "minus"),
    (28, "8"),
    (29, "0"),
    (30, "bracketright"),
    (31, "o"),
    (32, "u"),
    (33, "bracketleft"),
    (34, "i"),
    (35, "p"),
    (36, "enter"),
    (37, "l"),
    (38, "j"),
    (39, "quote"),
    (40, "k"),
    (41, "semicolon"),
    (42, "backslash"),
    (43, "comma"),
    (44, "slash"),
    (45, "n"),
    (46, "m"),
    (47, "period"),
    (48, "tab"),
    (49, "space"),
    (50, "backquote"),
    (51, "backspace"),
    (53, "escape"),
    (64, "f17"),
    (79, "f18"),
    (80, "f19"),
    (90, "f20"),
    (96, "f5"),
    (97, "f6"),
    (98, "f7"),
    (99, "f3"),
    (100, "f8"),
    (101, "f9"),
    (103, "f11"),
    (105, "f13"),
    (106, "f16"),
    (107, "f14"),
    (109, "f10"),
    (111, "f12"),
    (113, "f15"),
    (115, "home"),
    (116, "pageup"),
    (117, "delete"),
    (118, "f4"),
    (119, "end"),
    (120, "f2"),
    (121, "pagedown"),
    (122, "f1"),
    (123, "left"),
    (124, "right"),
    (125, "down"),
    (126, "up"),
];

/// Reads `ctrl+alt+shift+cmd+k`. Names are case-insensitive. Without a modifier only a function key is accepted, because a plain letter would stop
/// working everywhere else.
pub fn parse(text: &str) -> Result<Hotkey> {
    let (prefix, name) = match text.trim().rsplit_once('+') {
        Some((prefix, name)) => (Some(prefix), name),
        None => (None, text.trim()),
    };
    let mut mods = Mods::default();
    for part in prefix.into_iter().flat_map(|prefix| prefix.split('+')) {
        let slot = match part.trim().to_ascii_lowercase().as_str() {
            "cmd" | "command" | "super" => &mut mods.command,
            "shift" => &mut mods.shift,
            "alt" | "option" | "opt" => &mut mods.option,
            "ctrl" | "control" => &mut mods.control,
            other => bail!("unknown modifier {other:?} in {text:?}"),
        };
        if std::mem::replace(slot, true) {
            bail!("{text:?} names a modifier twice");
        }
    }
    let name = name.trim();
    let &(code, name) = KEYS
        .iter()
        .find(|(_, key)| key.eq_ignore_ascii_case(name))
        .with_context(|| format!("unknown key {name:?} in {text:?}"))?;
    let function_key = name.len() > 1 && name.starts_with('f');
    if !function_key && !(mods.command || mods.option || mods.control) {
        bail!("{text:?} needs Command, Option or Control");
    }
    Ok(Hotkey { key: Key(code), mods })
}

/// The accelerator [`parse`] reads back.
pub fn accelerator(hotkey: Hotkey) -> String {
    let Hotkey { key: Key(code), mods } = hotkey;
    let mut out = String::new();
    for (on, name) in [(mods.control, "ctrl+"), (mods.option, "alt+"), (mods.shift, "shift+"), (mods.command, "cmd+")] {
        if on {
            out.push_str(name);
        }
    }
    match KEYS.iter().find(|(candidate, _)| *candidate == code) {
        Some((_, name)) => out.push_str(name),
        None => out.push_str(&format!("key {code}")),
    }
    out
}

pub fn to_shortcut(hotkey: Hotkey) -> Option<Shortcut> {
    accelerator(hotkey).parse().ok()
}

pub fn from_shortcut(shortcut: &Shortcut) -> Result<Hotkey> {
    parse(&shortcut.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_survives_text_and_the_recorder() {
        for &(code, name) in KEYS {
            let hotkey = Hotkey { key: Key(code), mods: Mods { command: true, shift: true, ..Mods::default() } };
            assert_eq!(parse(&accelerator(hotkey)).unwrap(), hotkey, "{name}");
            let shortcut = to_shortcut(hotkey).unwrap_or_else(|| panic!("the recorder rejects {name}"));
            assert_eq!(from_shortcut(&shortcut).unwrap(), hotkey, "{name}");
        }
    }

    #[test]
    fn refuses_keys_that_would_break_typing() {
        for text in ["k", "shift+k", "f", "", "cmd+", "cmd+cmd+k", "hyper+k", "cmd+nope"] {
            assert!(parse(text).is_err(), "{text:?} was accepted");
        }
        assert_eq!(parse("f5").unwrap(), Hotkey { key: Key(96), mods: Mods::default() });
    }
}
