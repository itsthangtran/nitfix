//! Hotkey text such as `cmd+shift+k` for the command line, and `⇧⌘K` for the window and the menu.

use anyhow::{Context, Result, bail};
use nitfix_core::{Key, Mods, settings::Hotkey};

/// macOS virtual key code, name on the command line.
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

/// Reads `ctrl+alt+shift+cmd+k`. Names are case-insensitive.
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
    let &(code, _) = KEYS
        .iter()
        .find(|(_, key)| key.eq_ignore_ascii_case(name))
        .with_context(|| format!("unknown key {name:?} in {text:?}"))?;
    let hotkey = Hotkey { key: Key(code), mods };
    check(hotkey).with_context(|| format!("{text:?} is not possible"))?;
    Ok(hotkey)
}

fn name(key: Key) -> Option<&'static str> {
    KEYS.iter().find(|(code, _)| *code == key.0).map(|(_, name)| *name)
}

/// The number of a function key.
fn function(name: &str) -> Option<u8> {
    name.strip_prefix('f')?.parse().ok()
}

/// Without a modifier only a function key is accepted, because a plain letter would stop working
/// everywhere else.
pub fn check(hotkey: Hotkey) -> Result<()> {
    let name = name(hotkey.key).context("This key cannot be part of a shortcut.")?;
    let mods = hotkey.mods;
    if function(name).is_none() && !(mods.command || mods.option || mods.control) {
        bail!("A shortcut needs Command, Option or Control.");
    }
    Ok(())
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
    match name(hotkey.key) {
        Some(name) => out.push_str(name),
        None => out.push_str(&format!("key {code}")),
    }
    out
}

/// What macOS writes in menus, such as `⇧⌘K`.
pub fn symbols(hotkey: Hotkey) -> Option<String> {
    let mods = hotkey.mods;
    let pressed = [(mods.control, '⌃'), (mods.option, '⌥'), (mods.shift, '⇧'), (mods.command, '⌘')];
    let mut out: String = pressed.into_iter().filter_map(|(on, symbol)| on.then_some(symbol)).collect();
    out.push_str(match name(hotkey.key)? {
        "enter" => "↩",
        "tab" => "⇥",
        "space" => "Space",
        "backspace" => "⌫",
        "escape" => "⎋",
        "delete" => "⌦",
        "left" => "←",
        "right" => "→",
        "up" => "↑",
        "down" => "↓",
        "home" => "↖",
        "end" => "↘",
        "pageup" => "⇞",
        "pagedown" => "⇟",
        name if function(name).is_some() => return Some(out + &name.to_uppercase()),
        _ => return Some(out + &character(hotkey.key)?.to_uppercase().to_string()),
    });
    Some(out)
}

/// The character AppKit uses for the key in a menu.
pub fn character(key: Key) -> Option<char> {
    Some(match name(key)? {
        "equal" => '=',
        "minus" => '-',
        "bracketleft" => '[',
        "bracketright" => ']',
        "quote" => '\'',
        "semicolon" => ';',
        "backslash" => '\\',
        "comma" => ',',
        "slash" => '/',
        "period" => '.',
        "backquote" => '`',
        "enter" => '\r',
        "tab" => '\t',
        "space" => ' ',
        "backspace" => '\u{8}',
        "escape" => '\u{1b}',
        "up" => '\u{f700}',
        "down" => '\u{f701}',
        "left" => '\u{f702}',
        "right" => '\u{f703}',
        "delete" => '\u{f728}',
        "home" => '\u{f729}',
        "end" => '\u{f72b}',
        "pageup" => '\u{f72c}',
        "pagedown" => '\u{f72d}',
        name => match function(name) {
            Some(number) => char::from_u32(0xf703 + u32::from(number))?,
            None => name.chars().next()?,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_survives_text_and_has_its_own_symbol() {
        let mut seen = std::collections::HashSet::new();
        for &(code, name) in KEYS {
            let hotkey = Hotkey { key: Key(code), mods: Mods { command: true, shift: true, ..Mods::default() } };
            assert_eq!(parse(&accelerator(hotkey)).unwrap(), hotkey, "{name}");
            assert!(seen.insert((symbols(hotkey).unwrap(), character(hotkey.key).unwrap())), "{name}");
        }
        for (text, shown) in [("cmd+shift+k", "⇧⌘K"), ("ctrl+alt+f5", "⌃⌥F5"), ("alt+space", "⌥Space"), ("cmd+f", "⌘F")]
        {
            assert_eq!(symbols(parse(text).unwrap()).unwrap(), shown);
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
