//! Cleaning mode and cat mode: every key, click and gesture is swallowed until Command is
//! pressed six times.
//!
//! Three things end a lock on their own: the time limit, which the filter itself enforces even
//! when the rest of the app hangs; anything that hides the keyboard from the filter, such as a
//! password field or the lock screen; and the end of the process, which takes the tap along.

use crate::util::{self, Request};
use anyhow::{Result, bail};
use nitfix_core::{
    Feature, FeatureId, FilterSlot, Host, Input, InputFilter, Invocation, Key, Mods, MouseButton, Output, Signal,
    Verdict, settings::OptionSpec,
};
use nitfix_platform::{Rect, apps, cursor, log, shield, symbolic_hotkeys, tap};
use serde_json::Value;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const PRESSES: u32 = 6;
const PRESS_GAP: Duration = Duration::from_secs(2);
const TICK: Duration = Duration::from_secs(1);
/// How long the black screen still says how to leave.
const TEXT_TIME: Duration = Duration::from_secs(6);

static ACTIVE: AtomicBool = AtomicBool::new(false);

/// True while keys must reach nothing.
pub fn is_active() -> bool {
    ACTIVE.load(Ordering::Acquire)
}

struct InputLock {
    deadline: Instant,
    presses: u32,
    last_press: Option<Instant>,
    /// What went down during the lock. Other releases pass, so nothing pressed before the lock
    /// is left stuck.
    keys: Vec<Key>,
    mods: Vec<Key>,
    buttons: Vec<MouseButton>,
    done: bool,
}

impl InputLock {
    fn new(deadline: Instant) -> Self {
        Self {
            deadline,
            presses: 0,
            last_press: None,
            keys: Vec::new(),
            mods: Vec::new(),
            buttons: Vec::new(),
            done: false,
        }
    }

    /// Passes everything once `done`.
    fn step(&mut self, input: &Input, now: Instant) -> Verdict {
        self.done |= now >= self.deadline;
        if self.done {
            return Verdict::Pass;
        }
        let consumed = match input {
            Input::KeyDown(event) => {
                if !event.repeat {
                    self.presses = 0;
                    self.keys.push(event.key);
                }
                true
            }
            Input::KeyUp(event) => take(&mut self.keys, event.key),
            Input::ModsChanged { key, .. } if take(&mut self.mods, *key) => true,
            Input::ModsChanged { key, mods } if is_down(*key, *mods) => {
                self.mods.push(*key);
                self.count(*key, now);
                true
            }
            Input::ModsChanged { .. } => false,
            Input::MouseDown { button, .. } => {
                self.buttons.push(*button);
                true
            }
            Input::MouseUp { button, .. } => take(&mut self.buttons, *button),
            Input::MediaKey { .. } | Input::MouseMoved { .. } | Input::MouseDragged { .. } | Input::Scroll { .. } => {
                true
            }
        };
        if consumed && !self.done { Verdict::Consume } else { Verdict::Pass }
    }

    fn count(&mut self, key: Key, now: Instant) {
        if !matches!(key, LEFT_COMMAND | RIGHT_COMMAND) {
            self.presses = 0;
            return;
        }
        let in_time = self.last_press.is_some_and(|last| now.duration_since(last) < PRESS_GAP);
        self.presses = if in_time { self.presses + 1 } else { 1 };
        self.last_press = Some(now);
        self.done = self.presses >= PRESSES;
    }
}

const LEFT_COMMAND: Key = Key(55);
const RIGHT_COMMAND: Key = Key(54);

fn take<T: PartialEq>(held: &mut Vec<T>, item: T) -> bool {
    let index = held.iter().position(|other| *other == item);
    index.map(|index| held.swap_remove(index)).is_some()
}

fn is_down(key: Key, mods: Mods) -> bool {
    match key.0 {
        54 | 55 => mods.command,
        56 | 60 => mods.shift,
        58 | 61 => mods.option,
        59 | 62 => mods.control,
        63 => mods.function,
        _ => true,
    }
}

struct Filter {
    lock: InputLock,
    post: Box<dyn Fn(&'static str, Value) + Send + Sync>,
}

impl InputFilter for Filter {
    fn on_input(&mut self, input: &Input, _: Option<&str>) -> Verdict {
        let was_done = self.lock.done;
        let verdict = self.lock.step(input, Instant::now());
        if self.lock.done && !was_done {
            (self.post)("end", Value::Null);
        }
        verdict
    }
}

/// Everything in here undoes itself when dropped.
struct Session {
    started: Instant,
    deadline: Instant,
    shield: shield::Shield,
    layout: Vec<Rect>,
    _pointer: cursor::Frozen,
    _gestures: Option<shield::GestureBlock>,
}

pub struct LockMode {
    black: bool,
    session: Option<Session>,
}

impl LockMode {
    pub fn cleaning() -> Self {
        Self { black: true, session: None }
    }

    pub fn cat() -> Self {
        Self { black: false, session: None }
    }

    fn default_minutes(&self) -> f64 {
        if self.black { 10.0 } else { 120.0 }
    }

    fn cover(&self, left: Duration) -> Result<shield::Shield> {
        let minutes = left.as_secs().div_ceil(60).max(1);
        let limit = if minutes == 1 { "1 minute".into() } else { format!("{minutes} minutes") };
        if self.black {
            shield::Shield::black(&format!("Press Command six times to finish. Ends by itself after {limit}."))
        } else {
            shield::Shield::notice("Cat mode is on. Press Command six times to finish.")
        }
    }

    fn begin(&mut self, host: &dyn Host) -> Result<()> {
        if is_active() {
            bail!("Input is already locked");
        }
        if tap::secure_input() {
            bail!(
                "{} uses Secure Keyboard Entry, so the way out could not be seen. Close its password field first",
                secure_app()
            );
        }
        let options = host.options(self.id());
        let minutes = util::number(&options, "limit", self.default_minutes(), 1.0, 480.0);
        let limit = Duration::from_secs_f64(minutes * 60.0);
        let gestures = shield::block_gestures().inspect_err(|error| log::error(format_args!("{error:#}"))).ok();
        let layout = shield::layout();
        let shield = self.cover(limit)?;
        if self.black
            && let Err(error) = cursor::hide("cleaning-mode")
        {
            log::error(format_args!("{error:#}"));
        }
        let started = Instant::now();
        let deadline = started + limit;
        self.session =
            Some(Session { started, deadline, shield, layout, _pointer: cursor::freeze(), _gestures: gestures });
        ACTIVE.store(true, Ordering::Release);
        host.add_filter(
            self.id(),
            FilterSlot::Early,
            Box::new(Filter { lock: InputLock::new(deadline), post: host.poster(self.id()) }),
        );
        host.wake_after(self.id(), TICK, 1);
        Ok(())
    }

    fn end(&mut self, host: &dyn Host) {
        host.remove_filters(self.id());
        if self.session.take().is_some() {
            ACTIVE.store(false, Ordering::Release);
            cursor::show("cleaning-mode");
        }
    }

    fn tick(&mut self, host: &dyn Host) -> Result<()> {
        let Some(session) = &mut self.session else { return Ok(()) };
        let now = Instant::now();
        if now >= session.deadline || tap::secure_input() || shield::screen_locked() {
            self.end(host);
            return Ok(());
        }
        if self.black {
            let layout = shield::layout();
            if layout != session.layout {
                let left = session.deadline - now;
                let shield = self.cover(left)?;
                if let Some(session) = &mut self.session {
                    session.shield = shield;
                    session.layout = layout;
                    session.started = now;
                }
            } else if now - session.started >= TEXT_TIME {
                session.shield.hide_text();
            }
        }
        host.wake_after(self.id(), TICK, 1);
        Ok(())
    }
}

fn secure_app() -> String {
    let pid = shield::secure_input_owner();
    let app = pid.and_then(|pid| apps::running().into_iter().find(|app| app.pid == pid)).map(|app| app.name);
    let file = || pid.and_then(symbolic_hotkeys::executable).and_then(|path| Some(path.rsplit('/').next()?.to_owned()));
    app.filter(|name| !name.is_empty()).or_else(file).unwrap_or_else(|| "An app".into())
}

impl Feature for LockMode {
    fn id(&self) -> FeatureId {
        if self.black { FeatureId::CleaningMode } else { FeatureId::CatMode }
    }

    /// Runs after an option changes, which has already removed the filter.
    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        self.end(host);
        Ok(())
    }

    fn disable(&mut self, host: &dyn Host) -> Result<()> {
        self.end(host);
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        match signal {
            Signal::Custom { name: "end", .. } => self.end(host),
            Signal::Timer { .. } => {
                let result = self.tick(host);
                if result.is_err() {
                    self.end(host);
                }
                return result;
            }
            _ => {}
        }
        Ok(())
    }

    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        let on = self.session.is_some();
        match util::request(invocation, on)? {
            Request::Set(true) if !on => self.begin(host)?,
            Request::Set(false) => self.end(host),
            _ => {}
        }
        Ok(util::on_off(self.session.is_some()))
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![util::amount("limit", "Ends by itself after", "minutes", self.default_minutes(), 1.0, 480.0)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nitfix_core::KeyEvent;

    struct Bench {
        lock: InputLock,
        now: Instant,
    }

    impl Bench {
        fn new() -> Self {
            let now = Instant::now();
            Self { lock: InputLock::new(now + Duration::from_secs(600)), now }
        }

        fn after(&mut self, millis: u64, input: &Input) -> Verdict {
            self.now += Duration::from_millis(millis);
            self.lock.step(input, self.now)
        }

        /// Presses and releases Command.
        fn command(&mut self, millis: u64, key: Key) -> [Verdict; 2] {
            let down = Mods { command: true, ..Mods::default() };
            [
                self.after(millis, &Input::ModsChanged { key, mods: down }),
                self.after(50, &Input::ModsChanged { key, mods: Mods::default() }),
            ]
        }
    }

    fn key(code: u16) -> KeyEvent {
        KeyEvent { key: Key(code), mods: Mods::default(), repeat: false }
    }

    const MOVE: Input = Input::MouseMoved { at: (0.0, 0.0) };

    #[test]
    fn six_quick_command_presses_unlock_with_either_key() {
        let mut bench = Bench::new();
        for press in 0..5 {
            assert_eq!(
                bench.command(1900, if press % 2 == 0 { LEFT_COMMAND } else { RIGHT_COMMAND }),
                [Verdict::Consume, Verdict::Consume]
            );
        }
        assert_eq!(bench.after(0, &Input::KeyUp(key(3))), Verdict::Pass);
        bench.command(100, LEFT_COMMAND);
        assert!(bench.lock.done);
        assert_eq!(bench.after(0, &Input::KeyDown(key(0))), Verdict::Pass);
    }

    #[test]
    fn slow_presses_and_other_keys_start_the_count_again() {
        let mut bench = Bench::new();
        for _ in 0..12 {
            bench.command(2000, LEFT_COMMAND);
        }
        assert!(!bench.lock.done);
        for _ in 0..4 {
            bench.command(100, LEFT_COMMAND);
        }
        bench.after(10, &Input::KeyDown(key(0)));
        bench.command(100, LEFT_COMMAND);
        assert!(!bench.lock.done);
        for _ in 0..5 {
            bench.command(100, LEFT_COMMAND);
        }
        assert!(bench.lock.done);
    }

    #[test]
    fn the_time_limit_unlocks_without_the_engine() {
        let mut bench = Bench::new();
        assert_eq!(bench.after(599_000, &MOVE), Verdict::Consume);
        assert_eq!(bench.after(1_000, &MOVE), Verdict::Pass);
        assert!(bench.lock.done);
    }

    #[test]
    fn keys_from_the_starting_shortcut_are_released_but_new_ones_are_not() {
        let mut bench = Bench::new();
        assert_eq!(bench.after(10, &Input::KeyUp(key(40))), Verdict::Pass);
        assert_eq!(bench.after(10, &Input::ModsChanged { key: LEFT_COMMAND, mods: Mods::default() }), Verdict::Pass);
        assert_eq!(bench.after(10, &Input::KeyDown(key(40))), Verdict::Consume);
        assert_eq!(bench.after(10, &Input::KeyUp(key(40))), Verdict::Consume);
        assert_eq!(bench.after(10, &Input::KeyUp(key(40))), Verdict::Pass);
        let (button, at, mods) = (MouseButton::Left, (0.0, 0.0), Mods::default());
        assert_eq!(bench.after(10, &Input::MouseUp { button, at, mods }), Verdict::Pass);
        assert_eq!(bench.after(10, &Input::MouseDown { button, at, mods, clicks: 1 }), Verdict::Consume);
        assert_eq!(bench.after(10, &Input::MouseUp { button, at, mods }), Verdict::Consume);
    }

    #[test]
    fn a_key_held_since_before_the_lock_can_still_be_released() {
        let mut bench = Bench::new();
        assert_eq!(bench.after(10, &Input::KeyDown(KeyEvent { repeat: true, ..key(0) })), Verdict::Consume);
        assert_eq!(bench.after(10, &Input::KeyUp(key(0))), Verdict::Pass);
    }
}
