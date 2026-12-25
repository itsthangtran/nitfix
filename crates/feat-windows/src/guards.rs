//! Command+Q and Command+W need a deliberate gesture.

use crate::{
    common::{Options, app_list, choice, number},
    quit_last,
};
use anyhow::Result;
use nitfix_core::{
    Feature, FeatureId, FilterSlot, Host, Input, InputFilter, Key, KeyEvent, Mods, Signal, Synth, Verdict,
    settings::OptionSpec,
};
use nitfix_platform::{apps, keymap, overlay, synth};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

const TAB: Key = Key(48);
const COMMAND: Mods = Mods { command: true, shift: false, option: false, control: false, function: false };

/// Which gestures get through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Allowed {
    shift: bool,
    double: bool,
    hold: bool,
}

impl Allowed {
    fn parse(text: &str) -> Self {
        let any = !matches!(text, "shift" | "double-press" | "hold");
        Self { shift: any || text == "shift", double: any || text == "double-press", hold: any || text == "hold" }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    /// The guarded letter with Command. `armed` is false for apps without the guard.
    Press {
        shift: bool,
        repeat: bool,
        armed: bool,
    },
    Release,
    /// Command+Tab.
    Switcher,
    CommandUp,
    /// The timer of this hold ran out.
    Elapsed(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Effect {
    Pass,
    Swallow,
    /// Send the shortcut to the app.
    Deliver,
    /// Swallow and start a timer.
    Hold(u64),
}

/// One gesture, from Command going down to Command coming up.
#[derive(Debug, Default)]
struct Gesture {
    /// The letter is down and its events are not for the app.
    down: bool,
    pressed_once: bool,
    switching: bool,
    /// Number of the running timer.
    hold: Option<u64>,
    holds: u64,
}

impl Gesture {
    fn step(&mut self, allowed: Allowed, event: Event) -> Effect {
        match event {
            Event::Press { repeat: true, .. } => {
                if self.down {
                    Effect::Swallow
                } else {
                    Effect::Pass
                }
            }
            Event::Press { armed, .. } if !armed || self.switching => Effect::Pass,
            Event::Press { shift: true, .. } => {
                if !allowed.shift {
                    return Effect::Pass;
                }
                self.finish()
            }
            Event::Press { shift: false, .. } => {
                if allowed.double && self.pressed_once {
                    return self.finish();
                }
                self.down = true;
                self.pressed_once = true;
                if !allowed.hold {
                    return Effect::Swallow;
                }
                self.holds += 1;
                self.hold = Some(self.holds);
                Effect::Hold(self.holds)
            }
            Event::Release => {
                self.hold = None;
                if std::mem::take(&mut self.down) { Effect::Swallow } else { Effect::Pass }
            }
            Event::Switcher => {
                self.switching = true;
                Effect::Pass
            }
            Event::CommandUp => {
                self.hold = None;
                self.pressed_once = false;
                self.switching = false;
                Effect::Pass
            }
            Event::Elapsed(number) if self.hold == Some(number) => self.finish(),
            Event::Elapsed(_) => Effect::Pass,
        }
    }

    fn finish(&mut self) -> Effect {
        self.down = true;
        self.pressed_once = false;
        self.hold = None;
        Effect::Deliver
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Scope {
    All,
    Only(Vec<String>),
    Except(Vec<String>),
}

impl Scope {
    fn covers(&self, app: Option<&str>) -> bool {
        let Some(app) = app else { return false };
        match self {
            Self::All => true,
            Self::Only(apps) => apps.iter().any(|other| other == app),
            Self::Except(apps) => !apps.iter().any(|other| other == app),
        }
    }
}

struct GuardFilter {
    letter: char,
    allowed: Allowed,
    scope: Scope,
    gesture: Arc<Mutex<Gesture>>,
    post: Box<dyn Fn(&'static str, Value) + Send + Sync>,
}

fn lock(gesture: &Mutex<Gesture>) -> MutexGuard<'_, Gesture> {
    gesture.lock().unwrap_or_else(|broken| broken.into_inner())
}

impl GuardFilter {
    fn event(&self, input: &Input, front: Option<&str>) -> Option<Event> {
        let key = keymap::letter(self.letter);
        match input {
            // Repeats go on when Command is let go first, and must not type the letter.
            Input::KeyDown(KeyEvent { key: pressed, repeat: true, .. }) if *pressed == key => {
                Some(Event::Press { shift: false, repeat: true, armed: true })
            }
            // Control and Option make other shortcuts, such as locking the screen.
            Input::KeyDown(KeyEvent { key: pressed, mods, repeat })
                if *pressed == key && mods.command && !mods.control && !mods.option =>
            {
                Some(Event::Press { shift: mods.shift, repeat: *repeat, armed: self.scope.covers(front) })
            }
            Input::KeyDown(KeyEvent { key: TAB, mods, .. }) if mods.command => Some(Event::Switcher),
            Input::KeyUp(event) if event.key == key => Some(Event::Release),
            Input::ModsChanged { mods, .. } if !mods.command => Some(Event::CommandUp),
            _ => None,
        }
    }
}

impl InputFilter for GuardFilter {
    fn on_input(&mut self, input: &Input, front: Option<&str>) -> Verdict {
        let Some(event) = self.event(input, front) else { return Verdict::Pass };
        let (effect, stopped) = {
            let mut gesture = lock(&self.gesture);
            let holding = gesture.hold.is_some();
            let effect = gesture.step(self.allowed, event);
            (effect, holding && gesture.hold.is_none())
        };
        if stopped {
            (self.post)("stop", Value::Null);
        }
        match effect {
            Effect::Pass => Verdict::Pass,
            Effect::Swallow => Verdict::Consume,
            Effect::Hold(number) => {
                (self.post)("hold", json!(number));
                Verdict::Consume
            }
            Effect::Deliver => {
                if let Some(front) = front.filter(|_| self.letter == 'w') {
                    quit_last::command_w_sent(front);
                }
                Verdict::Replace(vec![Synth::KeyTap { key: keymap::letter(self.letter), mods: COMMAND }])
            }
        }
    }
}

pub struct Guard {
    id: FeatureId,
    letter: char,
    allowed: Allowed,
    duration: Duration,
    gesture: Arc<Mutex<Gesture>>,
}

pub fn features() -> Vec<Box<dyn Feature>> {
    [(FeatureId::GuardCommandW, 'w'), (FeatureId::GuardCommandQ, 'q')]
        .into_iter()
        .map(|(id, letter)| {
            Box::new(Guard {
                id,
                letter,
                allowed: Allowed::parse("any"),
                duration: Duration::from_secs(1),
                gesture: Arc::default(),
            }) as Box<dyn Feature>
        })
        .collect()
}

impl Feature for Guard {
    fn id(&self) -> FeatureId {
        self.id
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        let options = Options::load(host, self.id);
        self.allowed = Allowed::parse(options.text("gesture", "any"));
        self.duration = Duration::from_secs_f64(options.number("hold-seconds", 1.0).clamp(0.2, 5.0));
        self.gesture = Arc::default();
        let apps = options.apps("apps");
        let scope = match (self.letter, options.text("scope", "all")) {
            ('w', _) | (_, "include") => Scope::Only(apps),
            (_, "exclude") => Scope::Except(apps),
            _ => Scope::All,
        };
        keymap::refresh();
        let filter = GuardFilter {
            letter: self.letter,
            allowed: self.allowed,
            scope,
            gesture: self.gesture.clone(),
            post: host.poster(self.id),
        };
        host.add_filter(self.id, FilterSlot::Normal, Box::new(filter));
        Ok(())
    }

    fn disable(&mut self, _host: &dyn Host) -> Result<()> {
        overlay::hide_hold();
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        match signal {
            Signal::AppActivated { .. } => keymap::refresh(),
            Signal::Custom { name: "hold", data } => {
                let number = data.as_u64().unwrap_or_default();
                if lock(&self.gesture).hold != Some(number) {
                    return Ok(());
                }
                let app = apps::frontmost().map(|app| app.name).unwrap_or_default();
                let letter = self.letter.to_ascii_uppercase();
                let message = if self.letter == 'q' {
                    format!("Hold ⌘{letter} to quit {app}")
                } else {
                    format!("Hold ⌘{letter} to close the window")
                };
                overlay::show_hold(message, self.duration);
                host.wake_after(self.id, self.duration, number);
            }
            Signal::Custom { name: "stop", .. } => overlay::hide_hold(),
            Signal::Timer { token } => {
                let effect = lock(&self.gesture).step(self.allowed, Event::Elapsed(*token));
                if effect == Effect::Deliver {
                    overlay::hide_hold();
                    if self.letter == 'w'
                        && let Some(front) = apps::frontmost()
                    {
                        quit_last::command_w_sent(&front.bundle);
                    }
                    synth::post(&[Synth::KeyTap { key: keymap::letter(self.letter), mods: COMMAND }]);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        let letter = self.letter.to_ascii_uppercase();
        let gestures = [
            ("any", "Any of these".to_owned()),
            ("shift", format!("Shift+Command+{letter}")),
            ("double-press", format!("Press {letter} twice while holding Command")),
            ("hold", format!("Hold Command+{letter}")),
        ];
        let gestures: Vec<_> = gestures.iter().map(|(value, label)| (*value, label.as_str())).collect();
        let mut specs = vec![
            choice("gesture", "Gesture", "any", &gestures),
            number("hold-seconds", "Hold time", 1.0, (0.2, 5.0, 0.1), "s"),
        ];
        if self.letter == 'q' {
            let scopes =
                [("all", "All apps"), ("include", "Only the apps below"), ("exclude", "All apps but the ones below")];
            specs.push(choice("scope", "Use in", "all", &scopes));
            specs.push(app_list("apps", "Apps"));
        } else {
            specs.push(app_list("apps", "Use in these apps"));
        }
        specs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRESS: Event = Event::Press { shift: false, repeat: false, armed: true };
    const REPEAT: Event = Event::Press { shift: false, repeat: true, armed: true };
    const SHIFT: Event = Event::Press { shift: true, repeat: false, armed: true };

    fn run(gesture: &str, events: &[Event]) -> Vec<Effect> {
        let mut state = Gesture::default();
        events.iter().map(|event| state.step(Allowed::parse(gesture), *event)).collect()
    }

    #[test]
    fn a_single_press_never_reaches_the_app() {
        let events = [PRESS, Event::Release, Event::CommandUp];
        assert_eq!(run("double-press", &events), [Effect::Swallow, Effect::Swallow, Effect::Pass]);
        assert_eq!(run("any", &events), [Effect::Hold(1), Effect::Swallow, Effect::Pass]);
        assert_eq!(run("shift", &events), [Effect::Swallow, Effect::Swallow, Effect::Pass]);
    }

    #[test]
    fn two_presses_count_only_while_command_stays_down() {
        assert_eq!(run("double-press", &[PRESS, Event::Release, PRESS]).last(), Some(&Effect::Deliver));
        assert_eq!(
            run("double-press", &[PRESS, Event::Release, Event::CommandUp, PRESS]).last(),
            Some(&Effect::Swallow)
        );
        assert_eq!(run("hold", &[PRESS, Event::Release, PRESS]).last(), Some(&Effect::Hold(2)));
        // A third press starts over instead of quitting the next app.
        assert_eq!(
            run("double-press", &[PRESS, Event::Release, PRESS, Event::Release, PRESS]).last(),
            Some(&Effect::Swallow)
        );
    }

    #[test]
    fn holding_delivers_once_and_releasing_early_cancels() {
        let held = run("hold", &[PRESS, REPEAT, Event::Elapsed(1), REPEAT, Event::Release]);
        assert_eq!(held, [Effect::Hold(1), Effect::Swallow, Effect::Deliver, Effect::Swallow, Effect::Swallow]);
        assert_eq!(run("hold", &[PRESS, Event::Release, Event::Elapsed(1)]).last(), Some(&Effect::Pass));
        assert_eq!(run("hold", &[PRESS, Event::CommandUp, Event::Elapsed(1)]).last(), Some(&Effect::Pass));
        assert_eq!(run("hold", &[PRESS, Event::Release, PRESS, Event::Elapsed(1)]).last(), Some(&Effect::Pass));
    }

    #[test]
    fn shift_works_only_when_chosen() {
        assert_eq!(run("shift", &[SHIFT, Event::Release]), [Effect::Deliver, Effect::Swallow]);
        assert_eq!(run("hold", &[SHIFT, Event::Release]), [Effect::Pass, Effect::Pass]);
    }

    #[test]
    fn the_app_switcher_and_unguarded_apps_get_the_plain_shortcut() {
        assert_eq!(run("any", &[Event::Switcher, PRESS, REPEAT]), [Effect::Pass; 3]);
        assert_eq!(run("any", &[Event::Switcher, Event::CommandUp, PRESS]).last(), Some(&Effect::Hold(1)));
        assert_eq!(
            run("any", &[Event::Press { shift: false, repeat: false, armed: false }, Event::Release]),
            [Effect::Pass; 2]
        );
    }

    #[test]
    fn repeats_stay_swallowed_after_the_app_in_front_changed() {
        // The guarded app quit while Q was held; the next app must not get the repeats.
        let unarmed_repeat = Event::Press { shift: false, repeat: true, armed: false };
        assert_eq!(run("hold", &[PRESS, Event::Elapsed(1), unarmed_repeat]).last(), Some(&Effect::Swallow));
    }

    #[test]
    fn scopes_include_or_exclude() {
        let apps = vec!["a".to_owned()];
        assert!(Scope::Only(apps.clone()).covers(Some("a")) && !Scope::Only(apps.clone()).covers(Some("b")));
        assert!(!Scope::Except(apps.clone()).covers(Some("a")) && Scope::Except(apps).covers(Some("b")));
        assert!(!Scope::All.covers(None));
    }
}
