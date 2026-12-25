//! Hotkey text: `cmd+shift+k` for the command line, `⇧⌘K` for people.

use anyhow::{Context, Result, bail};
use nitfix_core::{Key, Mods, settings::Hotkey};
use rune::Shortcut;

/// macOS virtual key code, accelerator name (shared with `rune::Shortcut`), keycap.
const KEYS: &[(u16, &str, &str)] = &[
    (0, "a", "A"),
    (1, "s", "S"),
    (2, "d", "D"),
    (3, "f", "F"),
    (4, "h", "H"),
    (5, "g", "G"),
    (6, "z", "Z"),
    (7, "x", "X"),
    (8, "c", "C"),
    (9, "v", "V"),
    (11, "b", "B"),
    (12, "q", "Q"),
    (13, "w", "W"),
    (14, "e", "E"),
    (15, "r", "R"),
    (16, "y", "Y"),
    (17, "t", "T"),
    (18, "1", "1"),
    (19, "2", "2"),
    (20, "3", "3"),
    (21, "4", "4"),
    (22, "6", "6"),
    (23, "5", "5"),
    (24, "equal", "="),
    (25, "9", "9"),
    (26, "7", "7"),
    (27, "minus", "-"),
    (28, "8", "8"),
    (29, "0", "0"),
    (30, "bracketright", "]"),
    (31, "o", "O"),
    (32, "u", "U"),
    (33, "bracketleft", "["),
    (34, "i", "I"),
    (35, "p", "P"),
    (36, "enter", "↩"),
    (37, "l", "L"),
    (38, "j", "J"),
    (39, "quote", "'"),
    (40, "k", "K"),
    (41, "semicolon", ";"),
    (42, "backslash", "\\"),
    (43, "comma", ","),
    (44, "slash", "/"),
    (45, "n", "N"),
    (46, "m", "M"),
    (47, "period", "."),
    (48, "tab", "⇥"),
    (49, "space", "Space"),
    (50, "backquote", "`"),
    (51, "backspace", "⌫"),
    (53, "escape", "⎋"),
    (64, "f17", "F17"),
    (79, "f18", "F18"),
    (80, "f19", "F19"),
    (90, "f20", "F20"),
    (96, "f5", "F5"),
    (97, "f6", "F6"),
    (98, "f7", "F7"),
    (99, "f3", "F3"),
    (100, "f8", "F8"),
    (101, "f9", "F9"),
    (103, "f11", "F11"),
    (105, "f13", "F13"),
    (106, "f16", "F16"),
    (107, "f14", "F14"),
    (109, "f10", "F10"),
    (111, "f12", "F12"),
    (113, "f15", "F15"),
    (115, "home", "↖"),
    (116, "pageup", "⇞"),
    (117, "delete", "⌦"),
    (118, "f4", "F4"),
    (119, "end", "↘"),
    (120, "f2", "F2"),
    (121, "pagedown", "⇟"),
    (122, "f1", "F1"),
    (123, "left", "←"),
    (124, "right", "→"),
    (125, "down", "↓"),
    (126, "up", "↑"),
];

/// Reads `ctrl+alt+shift+cmd+k`. Names are case-insensitive, and a keycap such as `/` also names
/// its key. Without a modifier only a function key is accepted, because a plain letter would stop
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
    let &(code, name, _) = KEYS
        .iter()
        .find(|(_, key, cap)| key.eq_ignore_ascii_case(name) || cap.eq_ignore_ascii_case(name))
        .with_context(|| format!("unknown key {name:?} in {text:?}"))?;
    let function_key = name.len() > 1 && name.starts_with('f');
    if !function_key && !(mods.command || mods.option || mods.control) {
        bail!("{text:?} needs Command, Option or Control");
    }
    Ok(Hotkey { key: Key(code), mods })
}

/// The accelerator [`parse`] reads back.
pub fn accelerator(hotkey: Hotkey) -> String {
    spell(hotkey, ["ctrl+", "alt+", "shift+", "cmd+"], |(_, name, _)| name)
}

/// Keycaps in the order menus use, such as `⌃⌥⇧⌘K`.
pub fn display(hotkey: Hotkey) -> String {
    spell(hotkey, ["⌃", "⌥", "⇧", "⌘"], |(_, _, cap)| cap)
}

fn spell(hotkey: Hotkey, names: [&str; 4], key: fn(&(u16, &'static str, &'static str)) -> &'static str) -> String {
    let Hotkey { key: Key(code), mods } = hotkey;
    let mut out = String::new();
    for (on, name) in [mods.control, mods.option, mods.shift, mods.command].into_iter().zip(names) {
        if on {
            out.push_str(name);
        }
    }
    match KEYS.iter().find(|(candidate, ..)| *candidate == code) {
        Some(entry) => out.push_str(key(entry)),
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
        for &(code, name, _) in KEYS {
            let hotkey = Hotkey { key: Key(code), mods: Mods { command: true, shift: true, ..Mods::default() } };
            assert_eq!(parse(&accelerator(hotkey)).unwrap(), hotkey, "{name}");
            let shortcut = to_shortcut(hotkey).unwrap_or_else(|| panic!("the recorder rejects {name}"));
            assert_eq!(from_shortcut(&shortcut).unwrap(), hotkey, "{name}");
        }
    }

    #[test]
    fn modifiers_display_in_menu_order() {
        let hotkey = parse("Command+Shift+Option+Control+/").unwrap();
        assert_eq!(display(hotkey), "⌃⌥⇧⌘/");
        assert_eq!(accelerator(hotkey), "ctrl+alt+shift+cmd+slash");
    }

    #[test]
    fn refuses_keys_that_would_break_typing() {
        for text in ["k", "shift+k", "f", "", "cmd+", "cmd+cmd+k", "hyper+k", "cmd+nope"] {
            assert!(parse(text).is_err(), "{text:?} was accepted");
        }
        assert_eq!(parse("f5").unwrap(), Hotkey { key: Key(96), mods: Mods::default() });
    }
}
