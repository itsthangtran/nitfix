//! Gives a key press another meaning while files have the keyboard in Finder.

use crate::finder::ctx::{Ctx, FINDER, lock, tap};
use anyhow::{Context, Result};
use nitfix_core::{Input, InputFilter, Key, KeyEvent, Mods, Verdict, settings::Hotkey};
use nitfix_platform::keymap;
use serde_json::Value;
use std::sync::Arc;

pub type Poster = Box<dyn Fn(&'static str, Value) + Send + Sync>;

/// One key press that means something else in Finder.
pub struct Rule {
    /// Follows the keyboard layout.
    pub letter: char,
    pub mods: Mods,
    pub name: &'static str,
}

fn same_mods(a: Mods, b: Mods) -> bool {
    (a.command, a.shift, a.option, a.control) == (b.command, b.shift, b.option, b.control)
}

/// Takes the keys of its rules while Finder is in a fitting state and hands them to the engine,
/// which checks again before acting. A key that was let through keeps going through while held.
pub struct KeyFilter {
    pub ctx: Arc<Ctx>,
    rules: Vec<Rule>,
    post: Poster,
    held: Option<Key>,
}

impl KeyFilter {
    pub fn new(ctx: &Arc<Ctx>, rules: Vec<Rule>, post: Poster) -> Self {
        Self { ctx: ctx.clone(), rules, post, held: None }
    }

    /// The rest of a key press that was taken before.
    pub fn follow_up(&mut self, input: &Input) -> Option<Verdict> {
        match input {
            Input::KeyDown(event) if event.repeat && self.held == Some(event.key) => Some(Verdict::Consume),
            Input::KeyDown(event) => {
                self.held = None;
                event.repeat.then_some(Verdict::Pass)
            }
            Input::KeyUp(event) if self.held == Some(event.key) => {
                self.held = None;
                Some(Verdict::Consume)
            }
            _ => None,
        }
    }
}

impl InputFilter for KeyFilter {
    fn on_input(&mut self, input: &Input, front: Option<&str>) -> Verdict {
        lock(&self.ctx.cache).note(input);
        if let Some(verdict) = self.follow_up(input) {
            return verdict;
        }
        let Input::KeyDown(event) = input else { return Verdict::Pass };
        if front != Some(FINDER) {
            return Verdict::Pass;
        }
        let hit =
            self.rules.iter().find(|rule| keymap::letter(rule.letter) == event.key && same_mods(rule.mods, event.mods));
        match hit {
            Some(rule) if lock(&self.ctx.cache).allows() => {
                self.held = Some(event.key);
                (self.post)(rule.name, key_data(event));
                Verdict::Consume
            }
            _ => Verdict::Pass,
        }
    }
}

fn key_data(event: &KeyEvent) -> Value {
    serde_json::to_value(Hotkey { key: event.key, mods: event.mods }).unwrap_or_default()
}

/// Gives a taken key back to whatever has the keyboard.
pub fn give_back(data: &Value) -> Result<()> {
    let hotkey: Hotkey = serde_json::from_value(data.clone()).context("The key press is incomplete")?;
    tap(hotkey.key, hotkey.mods);
    Ok(())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::finder::{ctx::COMMAND, view::Focus};
    use std::sync::Mutex;

    const NONE: Mods = Mods { command: false, shift: false, option: false, control: false, function: false };

    pub fn down(key: u16, mods: Mods, repeat: bool) -> Input {
        Input::KeyDown(KeyEvent { key: Key(key), mods, repeat })
    }

    pub fn up(key: u16) -> Input {
        Input::KeyUp(KeyEvent { key: Key(key), mods: Mods::default(), repeat: false })
    }

    /// A poster that records names.
    pub fn recorder() -> (Poster, Arc<Mutex<Vec<&'static str>>>) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        (Box::new(move |name, _| lock(&sink).push(name)), seen)
    }

    fn filter(focus: Focus) -> (KeyFilter, Arc<Mutex<Vec<&'static str>>>) {
        let ctx = Arc::new(Ctx::default());
        lock(&ctx.cache).focus = focus;
        let (post, seen) = recorder();
        (KeyFilter::new(&ctx, vec![Rule { letter: 'n', mods: NONE, name: "new" }], post), seen)
    }

    #[test]
    fn a_taken_key_acts_once_and_never_leaks_its_repeats_or_release() {
        let (mut filter, seen) = filter(Focus::Files);
        for input in [down(45, NONE, false), down(45, NONE, true), down(45, NONE, true), up(45)] {
            assert_eq!(filter.on_input(&input, Some(FINDER)), Verdict::Consume);
        }
        assert_eq!(filter.on_input(&up(45), Some(FINDER)), Verdict::Pass);
        assert_eq!(*lock(&seen), ["new"]);
    }

    #[test]
    fn typing_other_apps_and_other_modifiers_pass() {
        for focus in [Focus::Text, Focus::Window, Focus::Other, Focus::Unknown] {
            let (mut filter, seen) = filter(focus);
            assert_eq!(filter.on_input(&down(45, NONE, false), Some(FINDER)), Verdict::Pass, "{focus:?}");
            // Holding the key while a rename ends must not start making files.
            lock(&filter.ctx.cache).focus = Focus::Files;
            assert_eq!(filter.on_input(&down(45, NONE, true), Some(FINDER)), Verdict::Pass);
            assert!(lock(&seen).is_empty());
        }
        let (mut filter, seen) = filter(Focus::Files);
        assert_eq!(filter.on_input(&down(45, NONE, false), Some("com.apple.TextEdit")), Verdict::Pass);
        assert_eq!(filter.on_input(&down(45, NONE, false), None), Verdict::Pass);
        assert_eq!(filter.on_input(&down(45, COMMAND, false), Some(FINDER)), Verdict::Pass);
        assert!(lock(&seen).is_empty());
    }
}
