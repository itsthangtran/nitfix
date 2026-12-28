//! Command+X copies and remembers it; the next Command+V becomes Finder's own
//! Option+Command+V, so the files move with its progress window and undo.

use crate::finder::{
    ctx::{COMMAND, Ctx, lock, tap},
    keys::{KeyFilter, Rule, give_back},
    view,
};
use anyhow::Result;
use nitfix_core::{
    Feature, FeatureId, Host, Input, InputFilter, Mods, Signal, Verdict,
    message::{self, Poster},
    settings::Hotkey,
};
use nitfix_platform::{keymap, pasteboard};
use serde::{Deserialize, Serialize};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const CHECK: Duration = Duration::from_millis(100);
/// Checks for the copy to arrive. A large selection takes Finder a moment.
const CHECKS: u8 = 30;

/// What the filter took, with the key.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
enum Message {
    Cut(Hotkey),
    Paste(Hotkey),
}

/// Counts are clipboard change counts.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    Idle,
    Copying { before: i64, checks: u8 },
    Cut { count: i64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    Cut,
    /// Command+X with no file selected.
    EmptyCut,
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
        // Finder answers the copy with its usual sound. Waiting for it would take the next copy for the cut.
        (_, Event::EmptyCut) => (Stage::Idle, vec![Effect::Copy]),
        (Stage::Copying { before, .. }, Event::Check) if count != before => (Stage::Cut { count }, Vec::new()),
        (Stage::Copying { checks: 0, .. }, Event::Check) => (Stage::Idle, Vec::new()),
        (Stage::Copying { before, checks }, Event::Check) => {
            (Stage::Copying { before, checks: checks - 1 }, vec![Effect::CheckLater])
        }
        (stage, Event::Check) => (stage, Vec::new()),
        (Stage::Copying { before, .. }, Event::Paste) if count != before => (Stage::Idle, vec![Effect::Move]),
        (Stage::Cut { count: cut }, Event::Paste) if count == cut => (Stage::Idle, vec![Effect::Move]),
        // Something else was copied since, or nothing was cut.
        (_, Event::Paste) => (Stage::Idle, vec![Effect::Paste]),
    }
}

struct CutFilter {
    keys: KeyFilter<Message>,
    armed: Arc<AtomicBool>,
}

impl InputFilter for CutFilter {
    fn on_input(&mut self, input: &Input, front: Option<&str>) -> Verdict {
        // Paste keeps its normal way until something was cut.
        if let Input::KeyDown(event) = input
            && !event.repeat
            && event.key == keymap::letter('v')
            && !self.armed.load(Ordering::Relaxed)
        {
            lock(&self.keys.ctx.cache).note(input);
            return self.keys.follow_up(input).unwrap_or(Verdict::Pass);
        }
        let verdict = self.keys.on_input(input, front);
        if let (Verdict::Consume, Input::KeyDown(event)) = (&verdict, input)
            && !event.repeat
            && event.key == keymap::letter('x')
        {
            self.armed.store(true, Ordering::Relaxed);
        }
        verdict
    }
}

pub struct CutPaste {
    ctx: Arc<Ctx>,
    stage: Stage,
    armed: Arc<AtomicBool>,
}

impl CutPaste {
    pub fn new(ctx: Arc<Ctx>) -> Self {
        Self { ctx, stage: Stage::Idle, armed: Arc::default() }
    }

    fn advance(&mut self, event: Event, host: &dyn Host) {
        let (stage, effects) = step(self.stage, event, pasteboard::change_count());
        self.stage = stage;
        self.armed.store(stage != Stage::Idle, Ordering::Relaxed);
        for effect in effects {
            match effect {
                Effect::Copy => tap(keymap::letter('c'), COMMAND),
                Effect::CheckLater => host.wake_after(self.id(), CHECK, 0),
                Effect::Move => tap(keymap::letter('v'), Mods { option: true, ..COMMAND }),
                Effect::Paste => tap(keymap::letter('v'), COMMAND),
            }
        }
    }
}

fn filter(ctx: &Arc<Ctx>, post: Poster<Message>, armed: Arc<AtomicBool>) -> CutFilter {
    let cut = Rule { letter: 'x', mods: COMMAND, message: Message::Cut };
    let paste = Rule { letter: 'v', mods: COMMAND, message: Message::Paste };
    CutFilter { keys: KeyFilter::new(ctx, vec![cut, paste], post), armed }
}

impl Feature for CutPaste {
    fn id(&self) -> FeatureId {
        FeatureId::FinderCutPaste
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        self.ctx.acquire(self.id())?;
        self.stage = Stage::Idle;
        self.armed.store(false, Ordering::Relaxed);
        let filter = filter(&self.ctx, message::poster(host, self.id()), self.armed.clone());
        host.add_filter(self.id(), Box::new(filter));
        Ok(())
    }

    fn disable(&mut self, host: &dyn Host) -> Result<()> {
        host.remove_filters(self.id());
        self.ctx.release(self.id());
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        self.ctx.on_signal(signal);
        match signal {
            Signal::Timer { .. } => self.advance(Event::Check, host),
            Signal::Custom(message) => {
                let (event, key) = match message::read(message)? {
                    Message::Cut(key) => (Event::Cut, key),
                    Message::Paste(key) => (Event::Paste, key),
                };
                if self.ctx.live() {
                    let is_empty = event == Event::Cut && view::nothing_selected();
                    self.advance(if is_empty { Event::EmptyCut } else { event }, host);
                } else {
                    self.armed.store(self.stage != Stage::Idle, Ordering::Relaxed);
                    give_back(key);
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
    use crate::finder::{
        ctx::FINDER,
        keys::tests::{down, recorder, up},
        view::Focus,
    };
    use nitfix_core::Key;
    use proptest::prelude::*;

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

    /// Events, each with whether something was copied right before it.
    fn steps(events: &'static [Event]) -> impl Strategy<Value = Vec<(Event, bool)>> {
        prop::collection::vec((prop::sample::select(events), any::<bool>()), 0..20)
    }

    proptest! {
        #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]

        #[test]
        fn a_paste_never_moves_once_the_clipboard_changed_after_the_cut(
            before in steps(&[Event::Cut, Event::Check, Event::Paste]),
            after in steps(&[Event::Check, Event::Paste]),
        ) {
            let (mut stage, mut count) = (Stage::Idle, 0);
            for (event, copied) in before {
                count += i64::from(copied);
                stage = step(stage, event, count).0;
            }
            stage = step(stage, Event::Cut, count).0;
            count += 1;
            stage = step(stage, Event::Check, count).0;
            prop_assert_eq!(stage, Stage::Cut { count });
            count += 1;
            for (event, copied) in after {
                count += i64::from(copied);
                let (next, effects) = step(stage, event, count);
                prop_assert!(!effects.contains(&Effect::Move), "{:?} moved in {:?}", event, stage);
                stage = next;
            }
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]

        #[test]
        fn nothing_moves_after_a_cut_of_nothing(
            before in steps(&[Event::Cut, Event::EmptyCut, Event::Check, Event::Paste]),
            after in steps(&[Event::Check, Event::Paste]),
        ) {
            let (mut stage, mut count) = (Stage::Idle, 0);
            for (event, copied) in before {
                count += i64::from(copied);
                stage = step(stage, event, count).0;
            }
            stage = step(stage, Event::EmptyCut, count).0;
            for (event, copied) in after {
                count += i64::from(copied);
                let (next, effects) = step(stage, event, count);
                prop_assert!(!effects.contains(&Effect::Move), "{:?} moved in {:?}", event, stage);
                stage = next;
            }
        }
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
        let key = |code| Hotkey { key: Key(code), mods: COMMAND };
        assert_eq!(*lock(&seen), [Message::Cut(key(7)), Message::Paste(key(9))]);
        assert_eq!(filter.on_input(&down(7, COMMAND, false), Some("com.apple.TextEdit")), Verdict::Pass);
    }
}
