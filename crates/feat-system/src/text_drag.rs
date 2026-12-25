//! Stops drags of selected text. macOS has a setting for it that text views since macOS 27 ignore,
//! so the drag itself is held back as well.

use crate::{app_prefs::Saved, state};
use anyhow::Result;
use nitfix_core::{Feature, FeatureId, FilterSlot, Host, Input, InputFilter, MouseButton, Synth, Verdict};
use nitfix_platform::{defaults::Domain, text_selection};
use serde_json::json;
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Sender},
    },
    time::{Duration, Instant},
};

const SETTING: &str = "NSDragAndDropTextDelay";
/// Milliseconds to hold the button before a text drag starts.
const NEVER: i64 = 100_000;
/// A drag that starts sooner selects text instead of moving it.
const HOLD: Duration = Duration::from_millis(120);
/// How long a drag waits for an app that does not say what is under the pointer.
const PATIENCE: Duration = Duration::from_millis(400);
/// A hand that holds still moves this many points.
const JITTER: f64 = 3.0;

type Point = (f64, f64);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    Open,
    Allowed,
    Blocked,
}

struct Press {
    number: u64,
    at: Point,
    since: Instant,
    drag: Drag,
    /// The app has not seen the pointer move.
    held_back: bool,
}

/// The last press an answer came for, with the answer in the lowest bit.
#[derive(Clone, Default)]
struct Answer(Arc<AtomicU64>);

impl Answer {
    fn give(&self, number: u64, selected: bool) {
        self.0.store(number << 1 | u64::from(selected), Ordering::Release);
    }

    fn of(&self, number: u64) -> Option<bool> {
        let answer = self.0.load(Ordering::Acquire);
        (answer >> 1 == number).then_some(answer & 1 == 1)
    }
}

struct Guard {
    ask: Sender<(u64, Point)>,
    answer: Answer,
    presses: u64,
    press: Option<Press>,
}

impl Guard {
    fn new(ask: Sender<(u64, Point)>, answer: Answer) -> Self {
        Self { ask, answer, presses: 0, press: None }
    }

    fn step(&mut self, input: &Input, now: Instant) -> Verdict {
        match input {
            Input::MouseDown { button: MouseButton::Left, at, mods, clicks } => {
                self.press = None;
                // More clicks and Shift change the selection, so those never move text.
                if *clicks <= 1 && !mods.shift {
                    self.presses += 1;
                    let asked = self.ask.send((self.presses, *at)).is_ok();
                    self.press = asked.then_some(Press {
                        number: self.presses,
                        at: *at,
                        since: now,
                        drag: Drag::Open,
                        held_back: false,
                    });
                }
            }
            Input::MouseDragged { button: MouseButton::Left, at } => {
                if let Some(press) = &mut self.press {
                    let held = now.saturating_duration_since(press.since);
                    if press.drag == Drag::Open {
                        press.drag = if held < HOLD {
                            let moved = (at.0 - press.at.0).hypot(at.1 - press.at.1) > JITTER;
                            if moved { Drag::Allowed } else { Drag::Open }
                        } else {
                            match self.answer.of(press.number) {
                                Some(true) => Drag::Blocked,
                                None if held < PATIENCE => {
                                    press.held_back = true;
                                    return Verdict::Consume;
                                }
                                _ => Drag::Allowed,
                            }
                        };
                    }
                    if press.drag == Drag::Blocked {
                        press.held_back = true;
                        return Verdict::Consume;
                    }
                }
            }
            // A release far from the press starts the drag after all, and the app then waits for another
            // one. Released where it was pressed, it is a click.
            Input::MouseUp { button: MouseButton::Left, .. } => {
                if let Some(press) = self.press.take().filter(|press| press.held_back && press.drag != Drag::Allowed) {
                    return Verdict::Replace(vec![Synth::Release { button: MouseButton::Left, at: press.at }]);
                }
            }
            _ => {}
        }
        Verdict::Pass
    }
}

impl InputFilter for Guard {
    fn on_input(&mut self, input: &Input, _front: Option<&str>) -> Verdict {
        self.step(input, Instant::now())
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
        let (ask, asked) = mpsc::channel::<(u64, Point)>();
        let answer = Answer::default();
        let give = answer.clone();
        // Ends with the filter, which owns the other end.
        std::thread::Builder::new().name("nitfix-text-drag".into()).spawn(move || {
            for (number, at) in asked {
                give.give(number, text_selection::is_at(at));
            }
        })?;
        host.add_filter(self.id(), FilterSlot::Normal, Box::new(Guard::new(ask, answer)));
        Ok(())
    }

    fn disable(&mut self, _host: &dyn Host) -> Result<()> {
        Saved::restore(&self.file(), &Domain::global(), SETTING).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nitfix_core::Mods;

    struct Bench {
        guard: Guard,
        asked: mpsc::Receiver<(u64, Point)>,
        now: Instant,
    }

    impl Bench {
        fn new() -> Self {
            let (ask, asked) = mpsc::channel();
            Self { guard: Guard::new(ask, Answer::default()), asked, now: Instant::now() }
        }

        fn after(&mut self, millis: u64, input: Input) -> Verdict {
            self.now += Duration::from_millis(millis);
            self.guard.step(&input, self.now)
        }

        fn press(&mut self, clicks: u8, mods: Mods) -> Verdict {
            self.after(0, Input::MouseDown { button: MouseButton::Left, at: (10.0, 10.0), mods, clicks })
        }

        fn drag(&mut self, millis: u64, x: f64) -> Verdict {
            self.after(millis, Input::MouseDragged { button: MouseButton::Left, at: (x, 10.0) })
        }

        fn release(&mut self) -> Verdict {
            let up = Input::MouseUp { button: MouseButton::Left, at: (90.0, 10.0), mods: Mods::default() };
            self.after(10, up)
        }

        fn reply(&self, selected: bool) {
            let (number, _) = self.asked.try_recv().expect("a question");
            self.guard.answer.give(number, selected);
        }
    }

    /// The release the app gets instead, where the button went down.
    fn click() -> Verdict {
        Verdict::Replace(vec![Synth::Release { button: MouseButton::Left, at: (10.0, 10.0) }])
    }

    #[test]
    fn a_held_selection_does_not_move_but_still_gets_its_click() {
        let mut bench = Bench::new();
        assert_eq!(bench.press(1, Mods::default()), Verdict::Pass);
        bench.reply(true);
        assert_eq!(bench.drag(50, 11.0), Verdict::Pass);
        assert_eq!(bench.drag(150, 12.0), Verdict::Consume);
        assert_eq!(bench.drag(900, 80.0), Verdict::Consume);
        assert_eq!(bench.release(), click());
    }

    #[test]
    fn other_drags_pass() {
        let mut bench = Bench::new();
        bench.press(1, Mods::default());
        bench.reply(false);
        assert_eq!(bench.drag(300, 40.0), Verdict::Pass);
        bench.release();

        // Selecting starts at once, also on top of an earlier selection.
        bench.press(1, Mods::default());
        bench.reply(true);
        assert_eq!(bench.drag(40, 30.0), Verdict::Pass);
        assert_eq!(bench.drag(400, 60.0), Verdict::Pass);
        bench.release();

        bench.press(2, Mods::default());
        assert_eq!(bench.drag(300, 40.0), Verdict::Pass);
        bench.press(1, Mods { shift: true, ..Mods::default() });
        assert_eq!(bench.drag(300, 40.0), Verdict::Pass);
        assert!(bench.asked.try_recv().is_err());
    }

    #[test]
    fn a_silent_app_delays_a_drag_only_briefly_and_an_old_answer_does_not_count() {
        let mut bench = Bench::new();
        bench.press(1, Mods::default());
        bench.reply(true);
        bench.release();
        bench.press(1, Mods::default());
        assert_eq!(bench.drag(200, 40.0), Verdict::Consume);
        assert_eq!(bench.drag(250, 60.0), Verdict::Pass);
        assert_eq!(bench.release(), Verdict::Pass);

        // Let go before the app answered: it saw no movement, so it gets no far release either.
        bench.press(1, Mods::default());
        assert_eq!(bench.drag(200, 40.0), Verdict::Consume);
        assert_eq!(bench.release(), click());
    }
}
