//! Centers and hides the mouse pointer.

use crate::util::{self, Request};
use anyhow::Result;
use nitfix_core::{
    Feature, FeatureId, FilterSlot, Host, Input, InputFilter, Invocation, Output, Signal, Verdict, settings::OptionSpec,
};
use nitfix_platform::{cursor, synth};
use serde_json::Value;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

const IDLE: &str = "hide-idle-pointer";
const TOGGLED: &str = "toggle-pointer";

pub struct CenterPointer;

impl Feature for CenterPointer {
    fn id(&self) -> FeatureId {
        FeatureId::CenterPointer
    }

    fn run(&mut self, _: &Invocation, _: &dyn Host) -> Result<Output> {
        cursor::center();
        Ok(Output::default())
    }
}

pub struct CenterOnWake;

impl Feature for CenterOnWake {
    fn id(&self) -> FeatureId {
        FeatureId::CenterPointerOnWake
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        match signal {
            // Displays are still being arranged at this moment.
            Signal::DidWake | Signal::ScreenUnlocked => host.wake_after(self.id(), Duration::from_millis(700), 1),
            Signal::Timer { .. } => cursor::center(),
            _ => {}
        }
        Ok(())
    }
}

/// Whether this input brings the pointer back. macOS also reports movement when something below
/// the pointer changes, even when hiding it, so the place has to differ.
fn shows_pointer(input: &Input, last: &mut (f64, f64)) -> bool {
    match input {
        Input::MouseMoved { at } | Input::MouseDragged { at, .. } => {
            let moved = (at.0 - last.0).hypot(at.1 - last.1) >= 1.0;
            if moved {
                *last = *at;
            }
            moved
        }
        Input::MouseUp { .. } => true,
        _ => false,
    }
}

/// Shared by the filter, which sees movement, and the feature, which hides.
struct Activity {
    start: Instant,
    /// Milliseconds from `start` to the last movement.
    last: AtomicU64,
    hidden: AtomicBool,
}

impl Activity {
    fn new() -> Self {
        Self { start: Instant::now(), last: AtomicU64::new(0), hidden: AtomicBool::new(false) }
    }

    fn now(&self) -> u64 {
        u64::try_from(self.start.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// Returns true when this movement has to bring the pointer back.
    fn note(&self, now: u64) -> bool {
        self.last.store(now, Ordering::Release);
        self.hidden.swap(false, Ordering::AcqRel)
    }

    /// Time left until the pointer may hide, or `None` when it is due.
    fn left(&self, now: u64, limit: Duration) -> Option<Duration> {
        let idle = Duration::from_millis(now.saturating_sub(self.last.load(Ordering::Acquire)));
        limit.checked_sub(idle).filter(|left| !left.is_zero())
    }
}

struct Watch {
    /// Where the pointer was at its last real movement.
    last: (f64, f64),
    activity: Arc<Activity>,
    post: Box<dyn Fn(&'static str, Value) + Send + Sync>,
}

impl InputFilter for Watch {
    fn on_input(&mut self, input: &Input, _: Option<&str>) -> Verdict {
        if shows_pointer(input, &mut self.last) && self.activity.note(self.activity.now()) {
            (self.post)("show", Value::Null);
        }
        Verdict::Pass
    }
}

pub struct HideIdle {
    activity: Arc<Activity>,
    limit: Duration,
}

impl HideIdle {
    pub fn new() -> Self {
        Self { activity: Arc::new(Activity::new()), limit: Duration::from_secs(3) }
    }
}

impl Feature for HideIdle {
    fn id(&self) -> FeatureId {
        FeatureId::HideIdlePointer
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        cursor::show(IDLE);
        self.limit = Duration::from_secs_f64(util::number(&host.options(self.id()), "seconds", 3.0, 1.0, 30.0));
        self.activity = Arc::new(Activity::new());
        let watch = Watch { last: synth::pointer(), activity: self.activity.clone(), post: host.poster(self.id()) };
        host.add_filter(self.id(), FilterSlot::Early, Box::new(watch));
        host.wake_after(self.id(), self.limit, 1);
        Ok(())
    }

    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        cursor::show(IDLE);
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        match signal {
            Signal::Timer { .. } => match self.activity.left(self.activity.now(), self.limit) {
                Some(left) => host.wake_after(self.id(), left, 1),
                None => {
                    // Hide first: a movement in between then still shows it again.
                    cursor::hide(IDLE)?;
                    self.activity.hidden.store(true, Ordering::Release);
                }
            },
            Signal::Custom { name: "show", .. } => {
                cursor::show(IDLE);
                host.wake_after(self.id(), self.limit, 1);
            }
            _ => {}
        }
        Ok(())
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![util::amount("seconds", "Hide after", "seconds", 3.0, 1.0, 30.0)]
    }
}

pub struct TogglePointer;

impl TogglePointer {
    fn show(&self, host: &dyn Host) {
        host.remove_filters(self.id());
        cursor::show(TOGGLED);
        cursor::show(IDLE);
    }
}

impl Feature for TogglePointer {
    fn id(&self) -> FeatureId {
        FeatureId::TogglePointer
    }

    fn disable(&mut self, host: &dyn Host) -> Result<()> {
        self.show(host);
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        if matches!(signal, Signal::Custom { name: "show", .. }) {
            self.show(host);
        }
        Ok(())
    }

    /// The state is whether the pointer is visible.
    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        let visible = !cursor::hidden();
        match util::request(invocation, visible)? {
            Request::Set(true) => self.show(host),
            Request::Set(false) if visible => {
                cursor::hide(TOGGLED)?;
                let activity = Arc::new(Activity::new());
                activity.hidden.store(true, Ordering::Release);
                let watch = Watch { last: synth::pointer(), activity, post: host.poster(self.id()) };
                host.add_filter(self.id(), FilterSlot::Early, Box::new(watch));
            }
            _ => {}
        }
        Ok(util::on_off(!cursor::hidden()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nitfix_core::{Mods, MouseButton};

    #[test]
    fn movement_restarts_the_wait_and_shows_the_pointer_once() {
        let activity = Activity::new();
        let limit = Duration::from_secs(3);
        assert!(!activity.note(1000));
        assert_eq!(activity.left(2500, limit), Some(Duration::from_millis(1500)));
        assert_eq!(activity.left(4000, limit), None);
        activity.hidden.store(true, Ordering::Release);
        assert!(activity.note(5000));
        assert!(!activity.note(5001));
        assert_eq!(activity.left(5001, limit), Some(limit));
    }

    #[test]
    fn moving_dragging_and_releasing_show_the_pointer_but_pressing_does_not() {
        let (button, at, mods) = (MouseButton::Left, (0.0, 0.0), Mods::default());
        let mut last = at;
        let mut shows = |input: &Input| shows_pointer(input, &mut last);
        assert!(!shows(&Input::MouseMoved { at }));
        assert!(!shows(&Input::MouseDown { button, at, mods, clicks: 1 }));
        assert!(shows(&Input::MouseUp { button, at, mods }));
        assert!(shows(&Input::MouseMoved { at: (0.0, 1.0) }));
        assert!(!shows(&Input::MouseMoved { at: (0.0, 1.0) }));
        assert!(shows(&Input::MouseDragged { button, at: (3.0, 1.0) }));
    }
}
