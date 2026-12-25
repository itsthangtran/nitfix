//! Command+X copies and remembers it; the next Command+V becomes the file manager's own
//! Option+Command+V, so the files move with its progress window and undo.

use crate::{
    behavior::{KeyFilter, On, Part, Poster, Rule, give_back},
    ctx::{COMMAND, Ctx, lock},
    view::{self, Focus},
};
use anyhow::Result;
use nitfix_core::{FeatureId, FilterSlot, Host, Input, InputFilter, Mods, Signal, Verdict};
use nitfix_platform::{apps, pasteboard};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const FORKLIFT: [&str; 4] = [
    "com.binarynights.ForkLift",
    "com.binarynights.ForkLift2",
    "com.binarynights.ForkLift-3",
    "com.binarynights.ForkLift-4",
];
const PLACES: &[Focus] = &[Focus::Files, Focus::Desktop];
const CHECK: Duration = Duration::from_millis(100);
/// Checks for the copy to arrive. A large selection takes Finder a moment.
const CHECKS: u8 = 30;

/// Counts are clipboard change counts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stage {
    #[default]
    Idle,
    Copying {
        before: i64,
        checks: u8,
    },
    Cut {
        count: i64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    Cut,
    Check,
    Paste,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Effect {
    Copy,
    CheckLater,
    Move,
    Paste,
}

fn step(stage: Stage, event: Event, count: i64) -> (Stage, Vec<Effect>) {
    match (stage, event) {
        (_, Event::Cut) => (Stage::Copying { before: count, checks: CHECKS }, vec![Effect::Copy, Effect::CheckLater]),
        (Stage::Copying { before, .. }, Event::Check) if count != before => (Stage::Cut { count }, Vec::new()),
        (Stage::Copying { checks: 0, .. }, Event::Check) => (Stage::Idle, Vec::new()),
        (Stage::Copying { before, checks }, Event::Check) => {
            (Stage::Copying { before, checks: checks - 1 }, vec![Effect::CheckLater])
        }
        (stage, Event::Check) => (stage, Vec::new()),
        (Stage::Copying { before, .. }, Event::Paste) if count != before => (Stage::Idle, vec![Effect::Move]),
        (Stage::Cut { count: cut }, Event::Paste) if count == cut => (Stage::Idle, vec![Effect::Move]),
        // Something else was copied since, or nothing was selected to cut.
        (_, Event::Paste) => (Stage::Idle, vec![Effect::Paste]),
    }
}

struct CutFilter {
    keys: KeyFilter,
    armed: Arc<AtomicBool>,
}

impl CutFilter {
    fn forklift(&mut self, input: &Input) -> Verdict {
        if let Some(verdict) = self.keys.follow_up(input) {
            return verdict;
        }
        let Input::KeyDown(event) = input else { return Verdict::Pass };
        if event.mods != COMMAND {
            return Verdict::Pass;
        }
        if event.key == self.keys.ctx.key('x') {
            self.armed.store(true, Ordering::Relaxed);
            return self.keys.take("forklift-cut", event);
        }
        if event.key == self.keys.ctx.key('v') && self.armed.load(Ordering::Relaxed) {
            return self.keys.take("forklift-paste", event);
        }
        Verdict::Pass
    }
}

impl InputFilter for CutFilter {
    fn on_input(&mut self, input: &Input, front: Option<&str>) -> Verdict {
        if front.is_some_and(|front| FORKLIFT.contains(&front)) {
            return self.forklift(input);
        }
        // Paste keeps its normal way until something was cut.
        if let Input::KeyDown(event) = input
            && !event.repeat
            && event.key == self.keys.ctx.key('v')
            && !self.armed.load(Ordering::Relaxed)
        {
            lock(&self.keys.ctx.cache).note(input);
            return self.keys.follow_up(input).unwrap_or(Verdict::Pass);
        }
        let verdict = self.keys.on_input(input, front);
        if let (Verdict::Consume, Input::KeyDown(event)) = (&verdict, input)
            && !event.repeat
            && event.key == self.keys.ctx.key('x')
        {
            self.armed.store(true, Ordering::Relaxed);
        }
        verdict
    }
}

#[derive(Default)]
pub struct CutPaste {
    stage: Stage,
    armed: Arc<AtomicBool>,
}

impl CutPaste {
    fn advance(&mut self, event: Event, ctx: &Ctx, host: &dyn Host) {
        let (stage, effects) = step(self.stage, event, pasteboard::change_count());
        self.stage = stage;
        self.armed.store(stage != Stage::Idle, Ordering::Relaxed);
        for effect in effects {
            match effect {
                Effect::Copy => ctx.press('c', COMMAND),
                Effect::CheckLater => host.wake_after(self.id(), CHECK, 0),
                Effect::Move => ctx.press('v', Mods { option: true, ..COMMAND }),
                Effect::Paste => ctx.press('v', COMMAND),
            }
        }
    }
}

fn filter(ctx: &Arc<Ctx>, post: Poster, armed: Arc<AtomicBool>) -> CutFilter {
    let rule = |letter, name| Rule { on: On::Letter(letter), mods: COMMAND, name, places: PLACES };
    CutFilter { keys: KeyFilter::new(ctx, vec![rule('x', "cut"), rule('v', "paste")], post), armed }
}

/// ForkLift has no cached focus, so its text fields are recognized here.
fn forklift_ready() -> bool {
    apps::frontmost()
        .is_some_and(|app| FORKLIFT.contains(&app.bundle.as_str()) && view::types_text(&app.bundle) == Some(false))
        && !view::launcher_open()
}

impl Part for CutPaste {
    fn id(&self) -> FeatureId {
        FeatureId::FinderCutPaste
    }

    fn start(&mut self, ctx: &Arc<Ctx>, host: &dyn Host) -> Result<()> {
        self.stage = Stage::Idle;
        self.armed.store(false, Ordering::Relaxed);
        host.add_filter(
            self.id(),
            FilterSlot::Normal,
            Box::new(filter(ctx, host.poster(self.id()), self.armed.clone())),
        );
        Ok(())
    }

    fn signal(&mut self, signal: &Signal, ctx: &Arc<Ctx>, host: &dyn Host) -> Result<()> {
        match signal {
            Signal::Timer { .. } => self.advance(Event::Check, ctx, host),
            Signal::Custom { name, data } => {
                let (ready, event) = match *name {
                    "cut" => (ctx.live(PLACES), Event::Cut),
                    "paste" => (ctx.live(PLACES), Event::Paste),
                    "forklift-cut" => (forklift_ready(), Event::Cut),
                    _ => (forklift_ready(), Event::Paste),
                };
                if ready {
                    self.advance(event, ctx, host);
                } else {
                    self.armed.store(self.stage != Stage::Idle, Ordering::Relaxed);
                    give_back(data)?;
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
    use crate::behavior::tests::{down, recorder, up};
    use crate::ctx::FINDER;

    #[test]
    fn a_cut_moves_once_and_then_pastes_normally() {
        let (stage, effects) = step(Stage::Idle, Event::Cut, 5);
        assert_eq!(effects, [Effect::Copy, Effect::CheckLater]);
        let (stage, _) = step(stage, Event::Check, 5);
        let (stage, _) = step(stage, Event::Check, 6);
        assert_eq!(stage, Stage::Cut { count: 6 });
        let (stage, effects) = step(stage, Event::Paste, 6);
        assert_eq!((stage, effects), (Stage::Idle, vec![Effect::Move]));
        assert_eq!(step(stage, Event::Paste, 6).1, [Effect::Paste]);
    }

    #[test]
    fn a_fast_paste_moves_before_the_copy_was_checked() {
        let (stage, _) = step(Stage::Idle, Event::Cut, 5);
        assert_eq!(step(stage, Event::Paste, 6).1, [Effect::Move]);
    }

    #[test]
    fn cutting_nothing_or_copying_since_never_moves() {
        let (mut stage, _) = step(Stage::Idle, Event::Cut, 5);
        assert_eq!(step(stage, Event::Paste, 5).1, [Effect::Paste]);
        for _ in 0..=CHECKS {
            stage = step(stage, Event::Check, 5).0;
        }
        assert_eq!(stage, Stage::Idle);
        assert_eq!(step(Stage::Cut { count: 6 }, Event::Paste, 7), (Stage::Idle, vec![Effect::Paste]));
    }

    #[test]
    fn paste_is_taken_only_after_a_cut() {
        let ctx = Arc::new(Ctx::default());
        lock(&ctx.cache).focus = Focus::Files;
        let (post, seen) = recorder();
        let mut filter = filter(&ctx, post, Arc::default());
        assert_eq!(filter.on_input(&down(9, COMMAND, false), Some(FINDER)), Verdict::Pass);
        assert_eq!(filter.on_input(&down(7, COMMAND, false), Some(FINDER)), Verdict::Consume);
        assert_eq!(filter.on_input(&up(7), Some(FINDER)), Verdict::Consume);
        assert_eq!(filter.on_input(&down(9, COMMAND, false), Some(FINDER)), Verdict::Consume);
        assert_eq!(filter.on_input(&up(9), Some(FINDER)), Verdict::Consume);
        // In a text field, both keys keep their text meaning.
        lock(&ctx.cache).focus = Focus::Text;
        assert_eq!(filter.on_input(&down(7, COMMAND, false), Some(FINDER)), Verdict::Pass);
        assert_eq!(filter.on_input(&down(9, COMMAND, false), Some(FINDER)), Verdict::Pass);
        assert_eq!(*lock(&seen), ["cut", "paste"]);
        assert_eq!(filter.on_input(&down(7, COMMAND, false), Some(FORKLIFT[0])), Verdict::Consume);
        assert_eq!(filter.on_input(&down(7, COMMAND, false), Some("com.apple.TextEdit")), Verdict::Pass);
    }
}
