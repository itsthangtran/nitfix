//! Shared option, argument and thread helpers.

use anyhow::{Result, bail};
use nitfix_core::{
    FeatureId, Invocation, Key, Mods, Output,
    settings::{Control, Hotkey, OptionSpec},
};
use nitfix_platform::{log, panels};
use serde_json::Value;

pub fn flag(options: &Value, key: &str, default: bool) -> bool {
    options.get(key).and_then(Value::as_bool).unwrap_or(default)
}

pub fn number(options: &Value, key: &str, default: f64, min: f64, max: f64) -> f64 {
    options.get(key).and_then(Value::as_f64).unwrap_or(default).clamp(min, max)
}

pub fn text<'a>(options: &'a Value, key: &str, default: &'a str) -> &'a str {
    options.get(key).and_then(Value::as_str).unwrap_or(default)
}

/// Strings from an array, or from text separated by commas or new lines.
pub fn list(options: &Value, key: &str) -> Vec<String> {
    let clean = |item: &str| Some(item.trim().to_owned()).filter(|item| !item.is_empty());
    match options.get(key) {
        Some(Value::Array(items)) => items.iter().filter_map(|item| clean(item.as_str()?)).collect(),
        Some(Value::String(items)) => items.split([',', '\n']).filter_map(clean).collect(),
        _ => Vec::new(),
    }
}

pub fn switch(key: &str, label: &str, default: bool) -> OptionSpec {
    OptionSpec { key: key.into(), label: label.into(), control: Control::Switch { default } }
}

pub fn choice(key: &str, label: &str, default: &str, choices: &[(&str, &str)]) -> OptionSpec {
    let choices = choices.iter().map(|(value, title)| ((*value).into(), (*title).into())).collect();
    OptionSpec { key: key.into(), label: label.into(), control: Control::Choice { default: default.into(), choices } }
}

pub fn amount(key: &str, label: &str, unit: &str, default: f64, min: f64, max: f64) -> OptionSpec {
    OptionSpec {
        key: key.into(),
        label: label.into(),
        control: Control::Number { default, min, max, step: 1.0, unit: unit.into() },
    }
}

/// `{"key": 17, "mods": {"command": true}}`. Missing modifiers are off.
pub fn hotkey(value: &Value) -> Option<Hotkey> {
    let key = Key(u16::try_from(value.get("key")?.as_u64()?).ok()?);
    let held = |name: &str| value.get("mods").is_some_and(|mods| flag(mods, name, false));
    let mods = Mods {
        command: held("command"),
        shift: held("shift"),
        option: held("option"),
        control: held("control"),
        function: held("function"),
    };
    Some(Hotkey { key, mods })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Request {
    Get,
    Set(bool),
}

/// Reads `args.state`; without one the action toggles.
pub fn request(invocation: &Invocation, now: bool) -> Result<Request> {
    match invocation.args.get("state") {
        None | Some(Value::Null) => Ok(Request::Set(!now)),
        Some(state) => match state.as_str() {
            Some("get") => Ok(Request::Get),
            Some("on") => Ok(Request::Set(true)),
            Some("off") => Ok(Request::Set(false)),
            Some("toggle") => Ok(Request::Set(!now)),
            _ => bail!("The state must be get, on, off or toggle"),
        },
    }
}

pub fn on_off(on: bool) -> Output {
    say(if on { "on" } else { "off" })
}

pub fn say(text: impl Into<String>) -> Output {
    Output { text: Some(text.into()), paths: Vec::new() }
}

/// Runs slow work that the user asked for, and shows an alert when it fails.
pub fn act(id: FeatureId, work: impl FnOnce() -> Result<()> + Send + 'static) -> Result<()> {
    background(id.slug(), move || {
        work().inspect_err(|error| panels::failure(&format!("{} did not work", id.descriptor().title), error))
    })
}

/// Runs slow work off the engine thread and only logs an error.
pub fn background(name: &'static str, work: impl FnOnce() -> Result<()> + Send + 'static) -> Result<()> {
    std::thread::Builder::new().name(format!("nitfix-{name}")).spawn(move || {
        if let Err(error) = work() {
            log::error(format_args!("{name}: {error:#}"));
        }
    })?;
    Ok(())
}

/// For example `⌃⌥⇧⌘K`. Letters follow the US layout.
pub fn describe(hotkey: Hotkey) -> String {
    let mods = hotkey.mods;
    let signs =
        [(mods.function, "fn "), (mods.control, "⌃"), (mods.option, "⌥"), (mods.shift, "⇧"), (mods.command, "⌘")];
    let held: String = signs.iter().filter(|(on, _)| *on).map(|(_, sign)| *sign).collect();
    held + &key_name(hotkey.key)
}

fn key_name(key: Key) -> String {
    const PRINTED: &[u8; 51] = b"ASDFHGZXCV\xA7BQWERYT123465=97-80]OU[IP\0LJ'K;\\,/NM.\0\0`";
    const F_KEYS: [u16; 20] =
        [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79, 80, 90];
    if let Some(index) = F_KEYS.iter().position(|code| *code == key.0) {
        return format!("F{}", index + 1);
    }
    let name = match key.0 {
        36 => "Return",
        48 => "Tab",
        49 => "Space",
        51 => "Delete",
        53 => "Esc",
        76 => "Enter",
        114 => "Help",
        115 => "Home",
        116 => "Page Up",
        117 => "Forward Delete",
        119 => "End",
        121 => "Page Down",
        123 => "←",
        124 => "→",
        125 => "↓",
        126 => "↑",
        code => match PRINTED.get(usize::from(code)) {
            Some(0) | None => return format!("Key {code}"),
            Some(letter) => return char::from(*letter).to_string(),
        },
    };
    name.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn asked(args: Value, now: bool) -> Result<Request> {
        request(&Invocation { args, ..Invocation::default() }, now)
    }

    #[test]
    fn state_defaults_to_toggle_and_rejects_nonsense() {
        assert_eq!(asked(Value::Null, true).unwrap(), Request::Set(false));
        assert_eq!(asked(json!({"state": "toggle"}), false).unwrap(), Request::Set(true));
        assert_eq!(asked(json!({"state": "on"}), true).unwrap(), Request::Set(true));
        assert_eq!(asked(json!({"state": "get"}), true).unwrap(), Request::Get);
        assert!(asked(json!({"state": "maybe"}), true).is_err());
        assert!(asked(json!({"state": 1}), true).is_err());
    }

    #[test]
    fn combinations_read_like_menus() {
        let name = |key, mods: Value| describe(hotkey(&json!({"key": key, "mods": mods})).unwrap());
        assert_eq!(name(40, json!({"control": true, "option": true, "shift": true, "command": true})), "⌃⌥⇧⌘K");
        assert_eq!(name(49, json!({"command": true})), "⌘Space");
        assert_eq!(name(50, json!({"command": true})), "⌘`");
        assert_eq!(name(47, json!({})), ".");
        assert_eq!(name(18, json!({})), "1");
        assert_eq!(name(29, json!({})), "0");
        assert_eq!(name(46, json!({})), "M");
        assert_eq!(name(103, json!({})), "F11");
        assert_eq!(name(200, json!({})), "Key 200");
    }

    #[test]
    fn lists_accept_arrays_and_typed_text() {
        assert_eq!(list(&json!({"a": ["One, two", " ", "Three"]}), "a"), ["One, two", "Three"]);
        assert_eq!(list(&json!({"a": "One, Two\nThree,"}), "a"), ["One", "Two", "Three"]);
        assert!(list(&Value::Null, "a").is_empty());
    }
}
