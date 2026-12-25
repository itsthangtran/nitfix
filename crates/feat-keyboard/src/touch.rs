//! Trackpad gestures: middle click, and volume or brightness by sliding.

use crate::{
    lock,
    steps::{CHECK, Level, Stepper},
    util,
};
use anyhow::Result;
use nitfix_core::{
    Feature, FeatureId, FilterSlot, Host, Input, InputFilter, MouseButton, Signal, Verdict, settings::OptionSpec,
};
use nitfix_platform::{
    cursor, hid,
    multitouch::{self, Finger},
    synth,
};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

const TAP_TIME: f64 = 0.35;
/// Fraction of the trackpad a finger may wander during a tap.
const TAP_MOVE: f32 = 0.05;
/// Trackpads can connect at any time and there is no signal for it.
const REFRESH: Duration = Duration::from_secs(15);
const REFRESH_TOKEN: u64 = 1;
const WOKEN: u64 = 2;

type Post = Box<dyn Fn(&'static str, Value) + Send + Sync>;

/// Keeps the trackpad list fresh. Returns true when the signal was one of its own.
fn keep_fresh(signal: &Signal, id: FeatureId, host: &dyn Host) -> bool {
    match signal {
        Signal::DidWake => host.wake_after(id, Duration::from_secs(2), WOKEN),
        Signal::Timer { token: WOKEN } => multitouch::refresh(true),
        Signal::Timer { token: REFRESH_TOKEN } => {
            multitouch::refresh(false);
            host.wake_after(id, REFRESH, REFRESH_TOKEN);
        }
        _ => return false,
    }
    true
}

/// Recognises a tap with an exact number of fingers. Every finger has to lift before the next.
struct Tap {
    wanted: usize,
    start: f64,
    most: usize,
    origins: Vec<Finger>,
    spoiled: bool,
}

impl Tap {
    fn new(wanted: usize) -> Self {
        Self { wanted, start: 0.0, most: 0, origins: Vec::new(), spoiled: false }
    }

    /// Returns true when this frame completes a tap.
    fn frame(&mut self, time: f64, fingers: &[Finger]) -> bool {
        if fingers.is_empty() {
            let done = self.most == self.wanted && !self.spoiled && time - self.start <= TAP_TIME;
            *self = Self::new(self.wanted);
            return done;
        }
        if self.most == 0 {
            self.start = time;
        }
        self.most = self.most.max(fingers.len());
        for finger in fingers {
            match self.origins.iter().find(|origin| origin.id == finger.id) {
                Some(origin) => self.spoiled |= (finger.x - origin.x).hypot(finger.y - origin.y) > TAP_MOVE,
                None => self.origins.push(*finger),
            }
        }
        false
    }
}

/// Turns a physical click with enough fingers into a middle click.
struct ClickSwap {
    wanted: usize,
    /// Set by a click and cleared once all fingers are up.
    used: Arc<AtomicBool>,
    fingers: Arc<AtomicUsize>,
    held: Vec<MouseButton>,
    post: Post,
}

impl InputFilter for ClickSwap {
    fn on_input(&mut self, input: &Input, _: Option<&str>) -> Verdict {
        match input {
            Input::MouseDown { button: button @ (MouseButton::Left | MouseButton::Right), at, .. }
                if self.fingers.load(Ordering::Acquire) == self.wanted =>
            {
                if !self.used.swap(true, Ordering::AcqRel) {
                    (self.post)("click", json!([at.0, at.1]));
                }
                self.held.push(*button);
                Verdict::Consume
            }
            Input::MouseUp { button, .. } if self.held.contains(button) => {
                self.held.retain(|other| other != button);
                Verdict::Consume
            }
            Input::MouseDragged { button, .. } if self.held.contains(button) => Verdict::Consume,
            _ => Verdict::Pass,
        }
    }
}

/// How long after a tap macOS may still press the left button for it.
const ECHO: Duration = Duration::from_millis(700);

/// What the trackpad and the mouse filter know about the current tap.
#[derive(Default)]
struct TapState {
    fingers: AtomicUsize,
    /// A press while fingers are down is a physical click, which is not a tap.
    clicked: AtomicBool,
    /// Set by a tap, until a finger lands again.
    echo: Mutex<Option<Instant>>,
}

impl TapState {
    /// Returns true when the tap that just ended counts.
    fn frame(&self, fingers: usize, tapped: bool, now: Instant) -> bool {
        self.fingers.store(fingers, Ordering::Release);
        let counts = tapped && !self.clicked.load(Ordering::Acquire);
        if fingers == 0 {
            self.clicked.store(false, Ordering::Release);
        }
        if (fingers > 0 || counts)
            && let Ok(mut echo) = self.echo.lock()
        {
            *echo = counts.then_some(now);
        }
        counts
    }

    /// With "drag with three fingers" on, macOS also presses the left button for a tap, after the fingers are up. A
    /// press of the person needs a finger on the trackpad first.
    fn is_echo(&self, now: Instant) -> bool {
        let tapped = self.echo.lock().ok().and_then(|mut echo| echo.take());
        tapped.is_some_and(|tapped| now.duration_since(tapped) < ECHO)
    }
}

/// Notes physical clicks, and drops the left click that macOS adds to a tap.
struct TapClicks {
    state: Arc<TapState>,
    dropping: bool,
}

impl InputFilter for TapClicks {
    fn on_input(&mut self, input: &Input, _: Option<&str>) -> Verdict {
        match input {
            Input::MouseDown { button, .. } => {
                self.dropping = *button == MouseButton::Left && self.state.is_echo(Instant::now());
                if self.dropping {
                    return Verdict::Consume;
                }
                if self.state.fingers.load(Ordering::Acquire) > 0 {
                    self.state.clicked.store(true, Ordering::Release);
                }
                Verdict::Pass
            }
            Input::MouseDragged { button: MouseButton::Left, .. } if self.dropping => Verdict::Consume,
            Input::MouseUp { button: MouseButton::Left, .. } if std::mem::take(&mut self.dropping) => Verdict::Consume,
            _ => Verdict::Pass,
        }
    }
}

#[derive(Default)]
pub struct MiddleClick {
    watch: Option<multitouch::Watch>,
}

impl Feature for MiddleClick {
    fn id(&self) -> FeatureId {
        FeatureId::TrackpadMiddleClick
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        self.watch = None;
        let options = host.options(self.id());
        let wanted = util::text(&options, "fingers", "3").parse().unwrap_or(3).clamp(3, 5);
        let post = host.poster(self.id());
        let filter: Box<dyn InputFilter>;
        if util::text(&options, "gesture", "tap") == "click" {
            let (clicked, fingers) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicUsize::new(0)));
            filter =
                Box::new(ClickSwap { wanted, used: clicked.clone(), fingers: fingers.clone(), held: Vec::new(), post });
            self.watch = Some(multitouch::watch(move |frame| {
                fingers.store(frame.fingers.len(), Ordering::Release);
                if frame.fingers.is_empty() {
                    clicked.store(false, Ordering::Release);
                }
            })?);
        } else {
            let state = Arc::new(TapState::default());
            filter = Box::new(TapClicks { state: state.clone(), dropping: false });
            let tap = Mutex::new(Tap::new(wanted));
            self.watch = Some(multitouch::watch(move |frame| {
                let tapped = !lock::is_active() && tap.lock().is_ok_and(|mut tap| tap.frame(frame.time, frame.fingers));
                if state.frame(frame.fingers.len(), tapped, Instant::now()) {
                    let (x, y) = synth::pointer();
                    post("click", json!([x, y]));
                }
            })?);
        }
        host.add_filter(self.id(), FilterSlot::Normal, filter);
        host.wake_after(self.id(), REFRESH, REFRESH_TOKEN);
        Ok(())
    }

    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        self.watch = None;
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        if let Signal::Custom { name: "click", data } = signal {
            if let (Some(x), Some(y)) = (data[0].as_f64(), data[1].as_f64()) {
                multitouch::middle_click((x, y));
            }
        } else {
            keep_fresh(signal, self.id(), host);
        }
        Ok(())
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![
            util::choice("gesture", "Gesture", "tap", &[("tap", "Tap"), ("click", "Click")]),
            util::choice("fingers", "Fingers", "3", &[("3", "3"), ("4", "4"), ("5", "5")]),
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Gesture {
    LeftSide,
    RightSide,
    Swipe(usize),
}

impl Gesture {
    fn parse(text: &str) -> Self {
        match text {
            "left-side" => Self::LeftSide,
            "swipe-3" => Self::Swipe(3),
            "swipe-4" => Self::Swipe(4),
            "swipe-5" => Self::Swipe(5),
            _ => Self::RightSide,
        }
    }

    fn fingers(self) -> usize {
        if let Self::Swipe(fingers) = self { fingers } else { 1 }
    }
}

const EDGE: f32 = 0.06;
/// How far from the edge a slide may drift once it began.
const EDGE_DRIFT: f32 = 0.15;
/// Travel before a slide counts, so that resting or clicking changes nothing.
const DEAD_ZONE: f32 = 0.03;

#[derive(Debug, Default, PartialEq)]
enum Phase {
    #[default]
    Idle,
    /// Where the fingers came down, on average.
    Armed { x: f32, y: f32 },
    /// Height of the last step.
    Sliding { y: f32 },
    /// Ignored until every finger is up.
    Dead,
}

struct Slide {
    gesture: Gesture,
    needs_shift: bool,
    /// Travel for one quarter step.
    unit: f32,
    phase: Phase,
}

impl Slide {
    /// `sensitivity` runs from 1 to 10. At 5 the whole trackpad height is the whole range.
    fn new(gesture: Gesture, sensitivity: f32, needs_shift: bool) -> Self {
        Self { gesture, needs_shift, unit: 0.08 / sensitivity, phase: Phase::Idle }
    }

    /// Quarter steps to move by now.
    fn frame(&mut self, fingers: &[Finger], shift: bool) -> i32 {
        let count = fingers.len();
        if count == 0 {
            self.phase = Phase::Idle;
            return 0;
        }
        let wanted = self.gesture.fingers();
        if count > wanted {
            self.phase = Phase::Dead;
        }
        if count != wanted {
            // Fingers land one after the other, but lifting one ends the slide.
            if matches!(self.phase, Phase::Armed { .. } | Phase::Sliding { .. }) {
                self.phase = Phase::Dead;
            }
            return 0;
        }
        let x = fingers.iter().map(|finger| finger.x).sum::<f32>() / count as f32;
        let y = fingers.iter().map(|finger| finger.y).sum::<f32>() / count as f32;
        let from_edge = match self.gesture {
            Gesture::LeftSide => x,
            Gesture::RightSide => 1.0 - x,
            Gesture::Swipe(_) => 0.0,
        };
        let is_side = wanted == 1;
        match self.phase {
            Phase::Dead => 0,
            Phase::Idle => {
                let allowed = from_edge <= EDGE && (!is_side || !self.needs_shift || shift);
                self.phase = if allowed { Phase::Armed { x, y } } else { Phase::Dead };
                0
            }
            _ if from_edge > EDGE_DRIFT => {
                self.phase = Phase::Dead;
                0
            }
            Phase::Armed { x: start_x, y: start_y } => {
                let (across, along) = ((x - start_x).abs(), (y - start_y).abs());
                if along >= DEAD_ZONE && along > across {
                    self.phase = Phase::Sliding { y };
                } else if across > DEAD_ZONE {
                    self.phase = Phase::Dead;
                }
                0
            }
            Phase::Sliding { y: last } => {
                let steps = ((y - last) / self.unit) as i32;
                self.phase = Phase::Sliding { y: last + steps as f32 * self.unit };
                steps
            }
        }
    }
}

pub struct SlideLevel {
    level: Level,
    stepper: Stepper,
    watch: Option<multitouch::Watch>,
}

impl SlideLevel {
    pub fn new(level: Level) -> Self {
        Self { level, stepper: Stepper::default(), watch: None }
    }

    fn default_gesture(&self) -> &'static str {
        if self.level == Level::Volume { "right-side" } else { "left-side" }
    }
}

impl Feature for SlideLevel {
    fn id(&self) -> FeatureId {
        match self.level {
            Level::Volume => FeatureId::TrackpadVolume,
            Level::Brightness => FeatureId::TrackpadBrightness,
        }
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        self.watch = None;
        self.stepper = Stepper::default();
        let options = host.options(self.id());
        let gesture = Gesture::parse(util::text(&options, "gesture", self.default_gesture()));
        let sensitivity = util::number(&options, "sensitivity", 5.0, 1.0, 10.0) as f32;
        let slide = Slide::new(gesture, sensitivity, util::flag(&options, "require-shift", false));
        let post = host.poster(self.id());
        // The trackpad that owns the slide, and where the pointer was when it began.
        let state = Mutex::new((slide, None::<usize>, None::<(f64, f64)>));
        self.watch = Some(multitouch::watch(move |frame| {
            if lock::is_active() {
                return;
            }
            let Ok(mut state) = state.lock() else { return };
            let (slide, device, pointer) = &mut *state;
            if device.is_some_and(|device| device != frame.device) {
                return;
            }
            *device = (!frame.fingers.is_empty()).then_some(frame.device);
            let steps = slide.frame(frame.fingers, slide.needs_shift && hid::modifiers().shift);
            if slide.gesture.fingers() == 1 && matches!(slide.phase, Phase::Sliding { .. }) {
                // One finger also moves the pointer, so hold it in place.
                cursor::warp(*pointer.get_or_insert_with(synth::pointer));
            } else {
                *pointer = None;
            }
            if steps != 0 {
                post("step", json!(steps));
            }
        })?);
        host.wake_after(self.id(), REFRESH, REFRESH_TOKEN);
        Ok(())
    }

    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        self.watch = None;
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        match signal {
            Signal::Custom { name: "step", data } => {
                let steps = data.as_i64().unwrap_or(0).clamp(-16, 16) as i32;
                self.stepper.move_by(self.level, steps, self.id(), host)
            }
            Signal::Timer { token: CHECK } => self.stepper.check(),
            signal => {
                keep_fresh(signal, self.id(), host);
                Ok(())
            }
        }
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        let gestures = [
            ("left-side", "Slide on the left side"),
            ("right-side", "Slide on the right side"),
            ("swipe-3", "Swipe with 3 fingers"),
            ("swipe-4", "Swipe with 4 fingers"),
            ("swipe-5", "Swipe with 5 fingers"),
        ];
        vec![
            util::choice("gesture", "Gesture", self.default_gesture(), &gestures),
            util::amount("sensitivity", "Sensitivity", "", 5.0, 1.0, 10.0),
            util::switch("require-shift", "Side slides need Shift", false),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(id: i32, x: f32, y: f32) -> Finger {
        Finger { id, x, y }
    }

    fn three(y: f32) -> [Finger; 3] {
        [at(1, 0.3, y), at(2, 0.5, y), at(3, 0.7, y)]
    }

    #[test]
    fn fingers_may_land_and_lift_one_by_one_in_a_tap() {
        let mut tap = Tap::new(3);
        assert!(!tap.frame(0.0, &three(0.5)[..1]));
        assert!(!tap.frame(0.02, &three(0.5)));
        assert!(!tap.frame(0.1, &three(0.5)[1..]));
        assert!(tap.frame(0.2, &[]));
        assert!(!tap.frame(0.21, &[]));
    }

    #[test]
    fn slow_moving_and_wrong_taps_do_nothing() {
        let mut tap = Tap::new(3);
        tap.frame(0.0, &three(0.5));
        assert!(!tap.frame(0.5, &[]));
        tap.frame(1.0, &three(0.5));
        tap.frame(1.1, &three(0.6));
        assert!(!tap.frame(1.2, &[]));
        tap.frame(2.0, &[at(1, 0.1, 0.1), at(2, 0.2, 0.1), at(3, 0.3, 0.1), at(4, 0.4, 0.1)]);
        assert!(!tap.frame(2.1, &[]));
        tap.frame(3.0, &three(0.5)[..2]);
        assert!(!tap.frame(3.1, &[]));
    }

    fn left(down: bool) -> Input {
        let (button, at, mods) = (MouseButton::Left, (1.0, 1.0), nitfix_core::Mods::default());
        if down { Input::MouseDown { button, at, mods, clicks: 1 } } else { Input::MouseUp { button, at, mods } }
    }

    #[test]
    fn the_left_click_that_macos_adds_to_a_tap_is_dropped_once() {
        let state = Arc::new(TapState::default());
        let mut filter = TapClicks { state: state.clone(), dropping: false };
        let now = Instant::now();
        state.frame(3, false, now);
        assert!(state.frame(0, true, now));
        assert_eq!(filter.on_input(&left(true), None), Verdict::Consume);
        assert_eq!(filter.on_input(&left(false), None), Verdict::Consume);
        assert_eq!(filter.on_input(&left(true), None), Verdict::Pass);
        assert_eq!(filter.on_input(&left(false), None), Verdict::Pass);
    }

    #[test]
    fn a_click_of_the_person_after_a_tap_passes() {
        let state = Arc::new(TapState::default());
        let mut filter = TapClicks { state: state.clone(), dropping: false };
        let now = Instant::now();
        state.frame(3, false, now);
        assert!(state.frame(0, true, now));
        state.frame(1, false, now);
        assert_eq!(filter.on_input(&left(true), None), Verdict::Pass);
        state.frame(0, false, now);
        // Too late to belong to the tap.
        assert!(state.frame(0, true, now) && !state.is_echo(now + ECHO));
    }

    #[test]
    fn only_a_press_with_fingers_down_spoils_a_tap() {
        let state = Arc::new(TapState::default());
        let mut filter = TapClicks { state: state.clone(), dropping: false };
        let now = Instant::now();
        // Tap to click presses the button once the finger is up.
        filter.on_input(&left(true), None);
        state.frame(3, false, now);
        assert!(state.frame(0, true, now));
        state.frame(3, false, now);
        filter.on_input(&left(true), None);
        assert!(!state.frame(0, true, now));
    }

    #[test]
    fn a_click_needs_all_fingers_up_before_the_next_one() {
        let (used, fingers, count) =
            (Arc::new(AtomicBool::new(false)), Arc::new(AtomicUsize::new(3)), Arc::new(AtomicUsize::new(0)));
        let clicks = count.clone();
        let post: Post = Box::new(move |_, _| {
            clicks.fetch_add(1, Ordering::Relaxed);
        });
        let mut swap = ClickSwap { wanted: 3, used: used.clone(), fingers: fingers.clone(), held: Vec::new(), post };
        let (button, at, mods) = (MouseButton::Left, (1.0, 1.0), nitfix_core::Mods::default());
        let down = Input::MouseDown { button, at, mods, clicks: 1 };
        let up = Input::MouseUp { button, at, mods };
        for _ in 0..2 {
            assert_eq!(swap.on_input(&down, None), Verdict::Consume);
            assert_eq!(swap.on_input(&up, None), Verdict::Consume);
        }
        assert_eq!(count.load(Ordering::Relaxed), 1);
        fingers.store(1, Ordering::Release);
        assert_eq!(swap.on_input(&down, None), Verdict::Pass);
        assert_eq!(swap.on_input(&up, None), Verdict::Pass);
    }

    /// Total steps while one finger moves in small moves.
    fn slide(slide: &mut Slide, x: f32, from: f32, to: f32, shift: bool) -> i32 {
        let total =
            (0..=100).map(|step| slide.frame(&[at(1, x, from + (to - from) * step as f32 / 100.0)], shift)).sum();
        slide.frame(&[], shift);
        total
    }

    #[test]
    fn side_slides_follow_the_finger_in_both_directions() {
        let mut state = Slide::new(Gesture::RightSide, 5.0, false);
        let up = slide(&mut state, 0.98, 0.1, 0.6, false);
        assert!((25..=31).contains(&up), "{up}");
        assert_eq!(slide(&mut state, 0.98, 0.6, 0.1, false), -up);
        assert_eq!(slide(&mut state, 0.5, 0.1, 0.9, false), 0);
        assert_eq!(slide(&mut state, 0.02, 0.1, 0.9, false), 0);
        assert!(slide(&mut Slide::new(Gesture::RightSide, 10.0, false), 0.98, 0.1, 0.6, false) > up);
    }

    #[test]
    fn a_side_slide_can_require_shift_and_ignores_a_resting_finger() {
        let mut state = Slide::new(Gesture::LeftSide, 5.0, true);
        assert_eq!(slide(&mut state, 0.02, 0.1, 0.9, false), 0);
        assert!(slide(&mut state, 0.02, 0.1, 0.9, true) > 0);
        assert_eq!(slide(&mut state, 0.02, 0.50, 0.52, true), 0);
    }

    #[test]
    fn a_second_finger_stops_a_side_slide_until_all_lift() {
        let mut state = Slide::new(Gesture::LeftSide, 5.0, false);
        state.frame(&[at(1, 0.02, 0.1)], false);
        state.frame(&[at(1, 0.02, 0.2)], false);
        assert!(state.frame(&[at(1, 0.02, 0.3)], false) > 0);
        assert_eq!(state.frame(&[at(1, 0.02, 0.4), at(2, 0.5, 0.5)], false), 0);
        assert_eq!(state.frame(&[at(1, 0.02, 0.6)], false), 0);
        assert_eq!(state.phase, Phase::Dead);
    }

    #[test]
    fn swipes_need_the_exact_fingers_and_a_vertical_move() {
        let mut state = Slide::new(Gesture::Swipe(3), 5.0, false);
        state.frame(&three(0.2)[..2], false);
        state.frame(&three(0.2), false);
        state.frame(&three(0.3), false);
        assert!(state.frame(&three(0.5), false) > 0);
        assert_eq!(state.frame(&three(0.8)[..2], false), 0);
        state.frame(&[], false);
        state.frame(&three(0.5), false);
        state.frame(&three(0.5).map(|finger| at(finger.id, finger.x + 0.1, finger.y)), false);
        assert_eq!(state.phase, Phase::Dead);
    }
}
