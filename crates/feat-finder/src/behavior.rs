//! The parts every Finder feature has in common: on and off, the `state` argument, key rules.

use crate::{
    ctx::{Ctx, FINDER, lock, tap},
    view::Focus,
};
use anyhow::{Context, Result, bail};
use nitfix_core::{
    Feature, FeatureId, Host, Input, InputFilter, Invocation, Key, KeyEvent, Mods, Output, Signal, Verdict,
    settings::{Hotkey, OptionSpec},
};
use serde_json::Value;
use std::sync::Arc;

pub type Poster = Box<dyn Fn(&'static str, Value) + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    Get,
    Set(bool),
    Toggle,
}

pub fn wanted(invocation: &Invocation) -> Result<Wanted> {
    match invocation.args.get("state").map(|state| state.as_str().unwrap_or_default()) {
        None | Some("toggle") => Ok(Wanted::Toggle),
        Some("get") => Ok(Wanted::Get),
        Some("on") => Ok(Wanted::Set(true)),
        Some("off") => Ok(Wanted::Set(false)),
        Some(other) => bail!("{other} is not a state. Use get, on, off or toggle"),
    }
}

pub fn state_output(on: bool) -> Output {
    Output { text: Some(if on { "on" } else { "off" }.into()), paths: Vec::new() }
}

/// What a background feature adds on top of [`Behavior`].
pub trait Part: Send {
    fn id(&self) -> FeatureId;

    /// Whether the part reads the cached keyboard focus, which costs an Accessibility observer.
    fn follows_focus(&self) -> bool {
        true
    }

    fn start(&mut self, ctx: &Arc<Ctx>, host: &dyn Host) -> Result<()>;

    /// Undoes `start`, also after it failed halfway.
    fn stop(&mut self, _ctx: &Arc<Ctx>, _host: &dyn Host) -> Result<()> {
        Ok(())
    }

    fn signal(&mut self, _signal: &Signal, _ctx: &Arc<Ctx>, _host: &dyn Host) -> Result<()> {
        Ok(())
    }

    fn specs(&self) -> Vec<OptionSpec> {
        Vec::new()
    }
}

/// Runs a [`Part`]. `run` with a state pauses and resumes it without touching the saved switch.
pub struct Behavior<P> {
    part: P,
    ctx: Arc<Ctx>,
    on: bool,
}

impl<P: Part> Behavior<P> {
    pub fn new(part: P, ctx: &Arc<Ctx>) -> Self {
        Self { part, ctx: ctx.clone(), on: false }
    }
}

impl<P: Part> Feature for Behavior<P> {
    fn id(&self) -> FeatureId {
        self.part.id()
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        self.on = true;
        if self.part.follows_focus() {
            self.ctx.acquire(self.part.id())?;
        }
        self.part.start(&self.ctx, host)
    }

    fn disable(&mut self, host: &dyn Host) -> Result<()> {
        self.on = false;
        host.remove_filters(self.part.id());
        self.ctx.release(self.part.id());
        self.part.stop(&self.ctx, host)
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        if !self.on {
            return Ok(());
        }
        self.ctx.on_signal(signal);
        self.part.signal(signal, &self.ctx, host)
    }

    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        let on = match wanted(invocation)? {
            Wanted::Get => self.on,
            Wanted::Set(on) => on,
            Wanted::Toggle => !self.on,
        };
        if on && !self.on {
            if let Err(problem) = self.enable(host) {
                self.disable(host)?;
                return Err(problem);
            }
        } else if !on && self.on {
            self.disable(host)?;
        }
        Ok(state_output(self.on))
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        self.part.specs()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    Key(Key),
    /// Follows the keyboard layout.
    Letter(char),
}

/// One key press that means something else in Finder.
#[derive(Clone, Debug)]
pub struct Rule {
    pub on: On,
    pub mods: Mods,
    pub name: &'static str,
    pub places: &'static [Focus],
}

pub fn same_mods(a: Mods, b: Mods) -> bool {
    (a.command, a.shift, a.option, a.control) == (b.command, b.shift, b.option, b.control)
}

/// Takes the keys of its rules while Finder is in a fitting state and hands them to the engine,
/// which checks again before acting. A key that was let through keeps going through while held.
pub struct KeyFilter {
    pub ctx: Arc<Ctx>,
    pub rules: Vec<Rule>,
    pub post: Poster,
    held: Option<Key>,
}

impl KeyFilter {
    pub fn new(ctx: &Arc<Ctx>, rules: Vec<Rule>, post: Poster) -> Self {
        Self { ctx: ctx.clone(), rules, post, held: None }
    }

    /// Consumes this press, its repeats and its release.
    pub fn take(&mut self, name: &'static str, event: &KeyEvent) -> Verdict {
        self.held = Some(event.key);
        (self.post)(name, key_data(event));
        Verdict::Consume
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
        let hit = self.rules.iter().find(|rule| {
            let key = match rule.on {
                On::Key(key) => key,
                On::Letter(letter) => self.ctx.key(letter),
            };
            key == event.key && same_mods(rule.mods, event.mods)
        });
        match hit.map(|rule| (rule.name, rule.places)) {
            Some((name, places)) if lock(&self.ctx.cache).allows(places) => self.take(name, event),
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

pub fn spec(key: &str, label: &str, control: nitfix_core::settings::Control) -> OptionSpec {
    OptionSpec { key: key.into(), label: label.into(), control }
}

pub fn choices(default: &str, all: &[(&str, &str)]) -> nitfix_core::settings::Control {
    nitfix_core::settings::Control::Choice {
        default: default.into(),
        choices: all.iter().map(|(id, label)| ((*id).into(), (*label).into())).collect(),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::Mutex;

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
        let rule = Rule { on: On::Key(Key(36)), mods: Mods::default(), name: "open", places: &[Focus::Files] };
        let (post, seen) = recorder();
        (KeyFilter::new(&ctx, vec![rule], post), seen)
    }

    const NONE: Mods = Mods { command: false, shift: false, option: false, control: false, function: false };

    #[test]
    fn a_taken_key_acts_once_and_never_leaks_its_repeats_or_release() {
        let (mut filter, seen) = filter(Focus::Files);
        for input in [down(36, NONE, false), down(36, NONE, true), down(36, NONE, true), up(36)] {
            assert_eq!(filter.on_input(&input, Some(FINDER)), Verdict::Consume);
        }
        assert_eq!(filter.on_input(&up(36), Some(FINDER)), Verdict::Pass);
        assert_eq!(*lock(&seen), ["open"]);
    }

    #[test]
    fn typing_other_apps_and_other_modifiers_pass() {
        for focus in [Focus::Text, Focus::QuickLook, Focus::Other, Focus::Sidebar, Focus::Unknown] {
            let (mut filter, seen) = filter(focus);
            assert_eq!(filter.on_input(&down(36, NONE, false), Some(FINDER)), Verdict::Pass, "{focus:?}");
            // Holding the key while a rename ends must not start opening files.
            lock(&filter.ctx.cache).focus = Focus::Files;
            assert_eq!(filter.on_input(&down(36, NONE, true), Some(FINDER)), Verdict::Pass);
            assert!(lock(&seen).is_empty());
        }
        let (mut filter, seen) = filter(Focus::Files);
        assert_eq!(filter.on_input(&down(36, NONE, false), Some("com.apple.TextEdit")), Verdict::Pass);
        assert_eq!(filter.on_input(&down(36, NONE, false), None), Verdict::Pass);
        assert_eq!(filter.on_input(&down(36, crate::ctx::COMMAND, false), Some(FINDER)), Verdict::Pass);
        assert!(lock(&seen).is_empty());
    }

    #[test]
    fn state_arguments_parse_and_reject_junk() {
        let run = |args: Value| wanted(&Invocation { args, ..Invocation::default() });
        assert_eq!(run(Value::Null).ok(), Some(Wanted::Toggle));
        assert_eq!(run(serde_json::json!({"state": "off"})).ok(), Some(Wanted::Set(false)));
        assert_eq!(run(serde_json::json!({"state": "get"})).ok(), Some(Wanted::Get));
        assert!(run(serde_json::json!({"state": "maybe"})).is_err());
        assert!(run(serde_json::json!({"state": 1})).is_err());
    }
}
