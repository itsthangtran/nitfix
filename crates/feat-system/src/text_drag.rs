//! Stops drags of selected text. macOS has a setting for it that text views since macOS 27 ignore.
//! They lift the text as soon as the button is held for a moment, even without movement, so a press
//! on selected text ends as a click before that.

use crate::{app_prefs::Saved, state};
use anyhow::Result;
use nitfix_core::{Feature, FeatureId, FilterSlot, Host, Input, InputFilter, Mods, MouseButton, Synth, Verdict};
use nitfix_platform::{defaults::Domain, synth, text_selection};
use serde_json::json;
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Sender},
    },
    thread,
    time::{Duration, Instant},
};

const SETTING: &str = "NSDragAndDropTextDelay";
/// Milliseconds to hold the button before a text drag starts.
const NEVER: i64 = 100_000;
/// A drag that starts sooner selects text instead of moving it.
const HOLD: Duration = Duration::from_millis(100);
/// A hand that holds still moves this many points.
const JITTER: f64 = 3.0;

type Point = (f64, f64);

/// Who decides about the newest press: whoever changes it first, the filter or the worker. Holds
/// the number of the press while it is open and the same number with `ENDED` after the worker
/// released it.
#[derive(Clone, Default)]
struct Turn(Arc<AtomicU64>);

const NONE: u64 = 0;
const ENDED: u64 = 1 << 63;

impl Turn {
    fn open(&self, number: u64) {
        self.0.store(number, Ordering::Release);
    }

    /// For the worker. False when the button moved or went up before.
    fn end(&self, number: u64) -> bool {
        self.0.compare_exchange(number, number | ENDED, Ordering::AcqRel, Ordering::Acquire).is_ok()
    }

    /// For the filter. False when the app already got its release.
    fn keep(&self, number: u64) -> bool {
        self.0.compare_exchange(number, NONE, Ordering::AcqRel, Ordering::Acquire).is_ok()
    }

    fn has_ended(&self, number: u64) -> bool {
        self.0.load(Ordering::Acquire) == number | ENDED
    }
}

struct Press {
    number: u64,
    at: Point,
    mods: Mods,
    since: Instant,
}

impl Press {
    /// Keeps the modifiers of the press, so a slow Command-click stays a Command-click.
    fn release(&self) -> Synth {
        Synth::Release { button: MouseButton::Left, at: self.at, mods: self.mods }
    }
}

struct Guard {
    ask: Sender<Press>,
    turn: Turn,
    presses: u64,
    /// The press the worker may still end, or has ended.
    press: Option<(u64, Point)>,
}

impl Guard {
    fn new(ask: Sender<Press>, turn: Turn) -> Self {
        Self { ask, turn, presses: 0, press: None }
    }
}

impl InputFilter for Guard {
    fn on_input(&mut self, input: &Input, _front: Option<&str>) -> Verdict {
        match input {
            Input::MouseDown { button: MouseButton::Left, at, mods, clicks } => {
                self.press = None;
                self.turn.open(NONE);
                // More clicks and Shift change the selection, and Control opens the menu, which can
                // be used by dragging. None of them moves text.
                if *clicks <= 1 && !mods.shift && !mods.control {
                    self.presses += 1;
                    self.turn.open(self.presses);
                    let press = Press { number: self.presses, at: *at, mods: *mods, since: Instant::now() };
                    self.press = self.ask.send(press).is_ok().then_some((self.presses, *at));
                }
            }
            Input::MouseDragged { button: MouseButton::Left, at } => {
                if let Some((number, start)) = self.press {
                    let still = (at.0 - start.0).hypot(at.1 - start.1) <= JITTER;
                    if self.turn.has_ended(number) || (!still && !self.turn.keep(number)) {
                        return Verdict::Consume;
                    }
                    if !still {
                        self.press = None;
                    }
                }
            }
            Input::MouseUp { button: MouseButton::Left, .. } => {
                if let Some((number, _)) = self.press.take()
                    && !self.turn.keep(number)
                {
                    return Verdict::Consume;
                }
            }
            _ => {}
        }
        Verdict::Pass
    }
}

/// Ends a press that rests on selected text.
fn watch(press: &Press, turn: &Turn) {
    if !text_selection::is_at(press.at) {
        return;
    }
    thread::sleep(HOLD.saturating_sub(press.since.elapsed()));
    if turn.end(press.number) {
        synth::post(&[press.release()]);
    }
}

pub struct BlockTextDrag;

impl BlockTextDrag {
    fn file(&self) -> state::File {
        state::File::new(self.id().slug())
    }
}

impl Feature for BlockTextDrag {
    fn id(&self) -> FeatureId {
        FeatureId::BlockTextDrag
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        Saved::replace(&self.file(), &Domain::global(), SETTING, Some(&json!(NEVER)))?;
        let (ask, asked) = mpsc::channel::<Press>();
        let turn = Turn::default();
        let worker = turn.clone();
        // Ends with the filter, which owns the other end.
        thread::Builder::new().name("nitfix-text-drag".into()).spawn(move || {
            for press in asked {
                watch(&press, &worker);
            }
        })?;
        host.add_filter(self.id(), FilterSlot::Normal, Box::new(Guard::new(ask, turn)));
        Ok(())
    }

    fn disable(&mut self, _host: &dyn Host) -> Result<()> {
        Saved::restore(&self.file(), &Domain::global(), SETTING).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Bench {
        guard: Guard,
        asked: mpsc::Receiver<Press>,
    }

    impl Bench {
        fn new() -> Self {
            let (ask, asked) = mpsc::channel();
            Self { guard: Guard::new(ask, Turn::default()), asked }
        }

        fn press(&mut self, clicks: u8, mods: Mods) -> Verdict {
            let down = Input::MouseDown { button: MouseButton::Left, at: (10.0, 10.0), mods, clicks };
            self.guard.on_input(&down, None)
        }

        fn drag(&mut self, x: f64) -> Verdict {
            self.guard.on_input(&Input::MouseDragged { button: MouseButton::Left, at: (x, 10.0) }, None)
        }

        fn release(&mut self) -> Verdict {
            let up = Input::MouseUp { button: MouseButton::Left, at: (90.0, 10.0), mods: Mods::default() };
            self.guard.on_input(&up, None)
        }

        /// What the worker does once the press rested on selected text. Returns whether it released.
        fn rest(&self) -> bool {
            self.guard.turn.end(self.asked.try_recv().expect("a question").number)
        }
    }

    #[test]
    fn a_resting_press_ends_early_and_the_app_sees_nothing_more_of_it() {
        let mut bench = Bench::new();
        assert_eq!(bench.press(1, Mods::default()), Verdict::Pass);
        assert_eq!(bench.drag(11.0), Verdict::Pass);
        assert!(bench.rest());
        for x in [11.5, 12.0, 80.0] {
            assert_eq!(bench.drag(x), Verdict::Consume);
        }
        assert_eq!(bench.release(), Verdict::Consume);

        // The next press starts over.
        assert_eq!(bench.press(1, Mods::default()), Verdict::Pass);
        assert_eq!(bench.release(), Verdict::Pass);
    }

    #[test]
    fn a_click_and_a_quick_selection_stay_as_they_are() {
        let mut bench = Bench::new();
        bench.press(1, Mods::default());
        assert_eq!(bench.release(), Verdict::Pass);
        assert!(!bench.rest());

        bench.press(1, Mods::default());
        assert_eq!(bench.drag(30.0), Verdict::Pass);
        assert!(!bench.rest());
        assert_eq!(bench.drag(60.0), Verdict::Pass);
        assert_eq!(bench.release(), Verdict::Pass);
    }

    #[test]
    fn a_late_answer_never_ends_a_newer_press() {
        let mut bench = Bench::new();
        bench.press(1, Mods::default());
        bench.release();
        bench.press(1, Mods::default());
        assert!(!bench.rest());
        assert_eq!(bench.release(), Verdict::Pass);
    }

    #[test]
    fn clicks_that_change_the_selection_are_not_watched() {
        let mut bench = Bench::new();
        bench.press(2, Mods::default());
        assert_eq!(bench.drag(40.0), Verdict::Pass);
        bench.press(1, Mods { shift: true, ..Mods::default() });
        assert_eq!(bench.drag(40.0), Verdict::Pass);
        assert!(bench.asked.try_recv().is_err());
    }

    #[test]
    fn a_menu_opened_with_control_can_be_used_by_dragging() {
        let mut bench = Bench::new();
        assert_eq!(bench.press(1, Mods { control: true, ..Mods::default() }), Verdict::Pass);
        assert!(bench.asked.try_recv().is_err());
        assert_eq!(bench.drag(40.0), Verdict::Pass);
        assert_eq!(bench.release(), Verdict::Pass);
    }

    #[test]
    fn a_press_ends_with_the_modifiers_it_began_with() {
        for mods in [Mods { command: true, ..Mods::default() }, Mods { option: true, ..Mods::default() }] {
            let mut bench = Bench::new();
            bench.press(1, mods);
            let press = bench.asked.try_recv().expect("a question");
            assert!(bench.guard.turn.end(press.number));
            assert_eq!(press.release(), Synth::Release { button: MouseButton::Left, at: (10.0, 10.0), mods });
            assert_eq!(bench.release(), Verdict::Consume);
        }
    }
}
