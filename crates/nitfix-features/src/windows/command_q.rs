//! Command+Q needs a deliberate gesture.

use anyhow::Result;
use nitfix_core::{
    Feature, FeatureId, Host, Input, InputFilter, Key, KeyEvent, Mods, Signal, Synth, Verdict,
    message::{self, Poster},
};
use nitfix_platform::{apps, keymap, overlay, synth};
use serde::{Deserialize, Serialize};
use std::{
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

const ID: FeatureId = FeatureId::GuardCommandQ;
const HOLD: Duration = Duration::from_secs(1);
const TAB: Key = Key(48);
const COMMAND: Mods = Mods { command: true, shift: false, option: false, control: false, function: false };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    /// Command+Q.
    Press {
        shift: bool,
        repeat: bool,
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
    /// Send Command+Q to the app.
    Deliver,
    /// Swallow and start a timer.
    Hold(u64),
}

/// One gesture, from Command going down to Command coming up.
#[derive(Debug, Default)]
struct Gesture {
    /// Q is down and its events are not for the app.
    down: bool,
    pressed_once: bool,
    switching: bool,
    /// Number of the running timer.
    hold: Option<u64>,
    holds: u64,
}

impl Gesture {
    fn step(&mut self, event: Event) -> Effect {
        match event {
            Event::Press { repeat: true, .. } => {
                if self.down {
                    Effect::Swallow
                } else {
                    Effect::Pass
                }
            }
            Event::Press { .. } if self.switching => Effect::Pass,
            Event::Press { shift, .. } if shift || self.pressed_once => self.finish(),
            Event::Press { .. } => {
                self.down = true;
                self.pressed_once = true;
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

#[derive(Serialize, Deserialize)]
enum Message {
    /// Q went down. Carries the number of its timer.
    Hold(u64),
    /// The hold ended before its timer.
    Stop,
}

struct GuardFilter {
    gesture: Arc<Mutex<Gesture>>,
    post: Poster<Message>,
}

fn lock(gesture: &Mutex<Gesture>) -> MutexGuard<'_, Gesture> {
    gesture.lock().unwrap_or_else(|broken| broken.into_inner())
}

fn command_q() -> Synth {
    Synth::KeyTap { key: keymap::letter('q'), mods: COMMAND }
}

fn event(input: &Input) -> Option<Event> {
    let key = keymap::letter('q');
    match input {
        // Repeats go on when Command is let go first, and must not type the letter.
        Input::KeyDown(KeyEvent { key: pressed, repeat: true, .. }) if *pressed == key => {
            Some(Event::Press { shift: false, repeat: true })
        }
        // Control and Option make other shortcuts, such as locking the screen.
        Input::KeyDown(KeyEvent { key: pressed, mods, .. })
            if *pressed == key && mods.command && !mods.control && !mods.option =>
        {
            Some(Event::Press { shift: mods.shift, repeat: false })
        }
        Input::KeyDown(KeyEvent { key: TAB, mods, .. }) if mods.command => Some(Event::Switcher),
        Input::KeyUp(event) if event.key == key => Some(Event::Release),
        Input::ModsChanged { mods, .. } if !mods.command => Some(Event::CommandUp),
        _ => None,
    }
}

impl InputFilter for GuardFilter {
    fn on_input(&mut self, input: &Input, _front: Option<&str>) -> Verdict {
        let Some(event) = event(input) else { return Verdict::Pass };
        let (effect, stopped) = {
            let mut gesture = lock(&self.gesture);
            let holding = gesture.hold.is_some();
            let effect = gesture.step(event);
            (effect, holding && gesture.hold.is_none())
        };
        if stopped {
            (self.post)(Message::Stop);
        }
        match effect {
            Effect::Pass => Verdict::Pass,
            Effect::Swallow => Verdict::Consume,
            Effect::Hold(number) => {
                (self.post)(Message::Hold(number));
                Verdict::Consume
            }
            Effect::Deliver => Verdict::Replace(vec![command_q()]),
        }
    }
}

#[derive(Default)]
pub struct GuardCommandQ {
    gesture: Arc<Mutex<Gesture>>,
}

impl Feature for GuardCommandQ {
    fn id(&self) -> FeatureId {
        ID
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        self.gesture = Arc::default();
        let filter = GuardFilter { gesture: self.gesture.clone(), post: message::poster(host, ID) };
        host.add_filter(ID, Box::new(filter));
        Ok(())
    }

    fn disable(&mut self, _host: &dyn Host) -> Result<()> {
        overlay::hide_hold();
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        match signal {
            Signal::Custom(message) => match message::read(message)? {
                Message::Hold(number) => {
                    if lock(&self.gesture).hold != Some(number) {
                        return Ok(());
                    }
                    let app = apps::frontmost().map(|app| app.name).unwrap_or_default();
                    overlay::show_hold(format!("Hold ⌘Q to quit {app}"), HOLD);
                    host.wake_after(ID, HOLD, number);
                }
                Message::Stop => overlay::hide_hold(),
            },
            Signal::Timer { token } => {
                let effect = lock(&self.gesture).step(Event::Elapsed(*token));
                if effect == Effect::Deliver {
                    overlay::hide_hold();
                    synth::post(&[command_q()]);
                }
            }
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const PRESS: Event = Event::Press { shift: false, repeat: false };
    const REPEAT: Event = Event::Press { shift: false, repeat: true };
    const SHIFT: Event = Event::Press { shift: true, repeat: false };

    fn run(events: &[Event]) -> Vec<Effect> {
        let mut state = Gesture::default();
        events.iter().map(|event| state.step(*event)).collect()
    }

    #[test]
    fn a_single_press_never_reaches_the_app() {
        assert_eq!(run(&[PRESS, Event::Release, Event::CommandUp]), [Effect::Hold(1), Effect::Swallow, Effect::Pass]);
    }

    #[test]
    fn two_presses_count_only_while_command_stays_down() {
        assert_eq!(run(&[PRESS, Event::Release, PRESS]).last(), Some(&Effect::Deliver));
        assert_eq!(run(&[PRESS, Event::Release, Event::CommandUp, PRESS]).last(), Some(&Effect::Hold(2)));
        // A third press starts over instead of quitting the next app.
        assert_eq!(run(&[PRESS, Event::Release, PRESS, Event::Release, PRESS]).last(), Some(&Effect::Hold(2)));
    }

    #[test]
    fn holding_delivers_once_and_releasing_early_cancels() {
        // The next app must not get the repeats after the first one quit.
        let held = run(&[PRESS, REPEAT, Event::Elapsed(1), REPEAT, Event::Release]);
        assert_eq!(held, [Effect::Hold(1), Effect::Swallow, Effect::Deliver, Effect::Swallow, Effect::Swallow]);
        assert_eq!(run(&[PRESS, Event::Release, Event::Elapsed(1)]).last(), Some(&Effect::Pass));
        assert_eq!(run(&[PRESS, Event::CommandUp, Event::Elapsed(1)]).last(), Some(&Effect::Pass));
        assert_eq!(
            run(&[PRESS, Event::Release, Event::CommandUp, PRESS, Event::Elapsed(1)]).last(),
            Some(&Effect::Pass),
            "the timer of an earlier press"
        );
    }

    #[test]
    fn shift_quits_at_once() {
        assert_eq!(run(&[SHIFT, Event::Release]), [Effect::Deliver, Effect::Swallow]);
    }

    fn events() -> impl Strategy<Value = Vec<Event>> {
        let event = prop_oneof![
            4 => Just(PRESS),
            2 => Just(REPEAT),
            1 => Just(SHIFT),
            3 => Just(Event::Release),
            1 => Just(Event::Switcher),
            2 => Just(Event::CommandUp),
            3 => (1..6u64).prop_map(Event::Elapsed),
        ];
        prop::collection::vec(event, 0..30)
    }

    proptest! {
        #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]

        #[test]
        fn a_short_press_never_quits_whatever_came_before(
            before in events(),
            repeats in 0..4usize,
            command_up_first: bool,
        ) {
            let mut state = Gesture::default();
            for event in before {
                state.step(event);
            }
            state.step(Event::CommandUp);
            let pressed = state.step(PRESS);
            let Effect::Hold(number) = pressed else { panic!("the press gave {pressed:?}") };
            let mut rest = vec![REPEAT; repeats];
            // The timers of earlier presses run out during this one, its own right after the first key comes up.
            rest.extend((1..number).map(Event::Elapsed));
            let (first, second) =
                if command_up_first { (Event::CommandUp, Event::Release) } else { (Event::Release, Event::CommandUp) };
            rest.extend([first, Event::Elapsed(number), second]);
            for event in rest {
                let effect = state.step(event);
                prop_assert_ne!(effect, Effect::Deliver, "{:?}", event);
                prop_assert!(event != REPEAT || effect == Effect::Swallow, "a repeat reached the app");
            }
        }

        #[test]
        fn a_quit_needs_a_second_press_shift_or_the_timer_of_the_current_hold(events in events()) {
            let mut state = Gesture::default();
            // What happened since Command last came up or an app last got the shortcut.
            let mut recent = Vec::new();
            let mut switcher = false;
            for event in events {
                let effect = state.step(event);
                if effect == Effect::Deliver {
                    let earned = match event {
                        Event::Press { shift, .. } => shift || recent.iter().any(|(earlier, _)| *earlier == PRESS),
                        Event::Elapsed(number) => recent
                            .iter()
                            .rposition(|step| *step == (PRESS, Effect::Hold(number)))
                            .is_some_and(|at| recent[at..].iter().all(|(later, _)| *later != Event::Release)),
                        _ => false,
                    };
                    prop_assert!(earned, "{:?} after {:?}", event, recent);
                    recent.clear();
                    continue;
                }
                if effect == Effect::Pass && matches!(event, Event::Press { repeat: false, .. }) {
                    prop_assert!(switcher, "{:?} passed after {:?}", event, recent);
                }
                recent.push((event, effect));
                match event {
                    Event::Switcher => switcher = true,
                    Event::CommandUp => {
                        switcher = false;
                        recent.clear();
                    }
                    _ => {}
                }
            }
        }
    }

    #[test]
    fn the_app_switcher_gets_the_plain_shortcut() {
        assert_eq!(run(&[Event::Switcher, PRESS, REPEAT]), [Effect::Pass; 3]);
        assert_eq!(run(&[Event::Switcher, Event::CommandUp, PRESS]).last(), Some(&Effect::Hold(1)));
    }
}
