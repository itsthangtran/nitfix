//! Changes what a click on Finder in the Dock does.

use crate::{
    behavior::{Part, Poster, choices, spec},
    ctx::{Ctx, FINDER, Lane, lock},
    remap::PLAIN,
    view,
};
use anyhow::{Context, Result};
use nitfix_core::{
    FeatureId, FilterSlot, Host, Input, InputFilter, MouseButton, Signal, Synth, Verdict,
    settings::{Control, OptionSpec},
};
use nitfix_platform::{Rect, apps, finder_events as events, log, screens, synth};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// The Dock, magnified, stays within this distance of a screen edge.
const REACH: f64 = 180.0;
const HOVER_PAUSE: Duration = Duration::from_millis(60);
/// A longer press opens the Dock menu.
const LONG_PRESS: Duration = Duration::from_millis(450);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    System,
    NewWhenFocused,
    AlwaysNew,
    OtherApp,
}

impl Mode {
    fn read(options: &Value) -> Self {
        match options.get("click").and_then(Value::as_str) {
            Some("system") => Self::System,
            Some("always-new") => Self::AlwaysNew,
            Some("app") => Self::OtherApp,
            _ => Self::NewWhenFocused,
        }
    }
}

#[derive(Debug, Default)]
struct Shared {
    screens: Vec<Rect>,
    /// Finder's icon as last seen under the pointer.
    icon: Option<Rect>,
}

impl Shared {
    fn near_edge(&self, (x, y): (f64, f64)) -> bool {
        self.screens.iter().filter(|screen| screen.contains((x, y))).any(|screen| {
            screen.y + screen.height - y < REACH || x - screen.x < REACH || screen.x + screen.width - x < REACH
        })
    }
}

#[derive(Clone, Copy)]
struct Press {
    at: (f64, f64),
    since: Instant,
    focused: bool,
}

struct DockFilter {
    mode: Mode,
    shared: Arc<Mutex<Shared>>,
    post: Poster,
    hovered: Option<Instant>,
    press: Option<Press>,
    /// The press was kept from the Dock, so its release must be too.
    taken: bool,
}

impl InputFilter for DockFilter {
    fn on_input(&mut self, input: &Input, front: Option<&str>) -> Verdict {
        match input {
            Input::MouseMoved { at } if self.mode == Mode::OtherApp => {
                if self.hovered.is_none_or(|last| last.elapsed() >= HOVER_PAUSE) && lock(&self.shared).near_edge(*at) {
                    self.hovered = Some(Instant::now());
                    (self.post)("hover", json!(at));
                }
            }
            Input::MouseDown { button: MouseButton::Left, at, mods, .. } => {
                (self.press, self.taken) = (None, false);
                let shared = lock(&self.shared);
                if *mods != PLAIN || !shared.near_edge(*at) {
                    return Verdict::Pass;
                }
                if self.mode == Mode::OtherApp {
                    if shared.icon.is_some_and(|icon| icon.contains(*at)) {
                        self.taken = true;
                        (self.post)("open", json!(at));
                        return Verdict::Consume;
                    }
                    return Verdict::Pass;
                }
                self.press = Some(Press { at: *at, since: Instant::now(), focused: front == Some(FINDER) });
                (self.post)("press", json!(at));
            }
            Input::MouseDragged { button: MouseButton::Left, .. } if self.taken => return Verdict::Consume,
            Input::MouseUp { button: MouseButton::Left, at, .. } => {
                if std::mem::take(&mut self.taken) {
                    return Verdict::Consume;
                }
                if let Some(press) = self.press.take()
                    && press.since.elapsed() < LONG_PRESS
                    && (press.at.0 - at.0).abs() < 5.0
                    && (press.at.1 - at.1).abs() < 5.0
                {
                    (self.post)("click", json!(press.focused));
                }
            }
            _ => {}
        }
        Verdict::Pass
    }
}

/// Whether to add a window. Finder opens the first one itself.
fn wants_window(mode: Mode, focused: bool, windows_before: usize) -> bool {
    windows_before > 0 && (mode == Mode::AlwaysNew || (mode == Mode::NewWhenFocused && focused))
}

pub struct DockClick {
    shared: Arc<Mutex<Shared>>,
    mode: Mode,
    /// Windows when the button went down on Finder's icon, `None` anywhere else.
    windows: Arc<Mutex<Option<usize>>>,
    hovered: Option<(f64, f64)>,
    lane: Option<Lane>,
}

impl Default for DockClick {
    fn default() -> Self {
        Self { shared: Arc::default(), mode: Mode::System, windows: Arc::default(), hovered: None, lane: None }
    }
}

impl DockClick {
    fn read_screens(&self) {
        match screens::all() {
            Ok(all) => lock(&self.shared).screens = all.into_iter().map(|screen| screen.frame).collect(),
            Err(problem) => log::error(format_args!("reading the displays failed: {problem:#}")),
        }
    }

    /// Looks again until the pointer rests, because the filter skips quick moves.
    fn hover(&mut self, at: (f64, f64), host: &dyn Host) {
        self.hovered = Some(at);
        lock(&self.shared).icon = view::dock_icon_at(at);
        host.wake_after(self.id(), HOVER_PAUSE, 0);
    }
}

fn point(data: &Value) -> Result<(f64, f64)> {
    serde_json::from_value(data.clone()).context("The click has no position")
}

fn plain_click(at: (f64, f64)) {
    synth::post(&[Synth::Click { button: MouseButton::Left, at, mods: PLAIN }]);
}

impl Part for DockClick {
    fn id(&self) -> FeatureId {
        FeatureId::FinderDockClick
    }

    fn follows_focus(&self) -> bool {
        false
    }

    fn start(&mut self, _ctx: &Arc<Ctx>, host: &dyn Host) -> Result<()> {
        self.mode = Mode::read(&host.options(self.id()));
        self.lane = Some(Lane::new(self.id()));
        if self.mode == Mode::System {
            return Ok(());
        }
        self.read_screens();
        let filter = DockFilter {
            mode: self.mode,
            shared: self.shared.clone(),
            post: host.poster(self.id()),
            hovered: None,
            press: None,
            taken: false,
        };
        host.add_filter(self.id(), FilterSlot::Normal, Box::new(filter));
        Ok(())
    }

    fn stop(&mut self, _ctx: &Arc<Ctx>, _host: &dyn Host) -> Result<()> {
        *self = Self::default();
        Ok(())
    }

    fn signal(&mut self, signal: &Signal, _ctx: &Arc<Ctx>, host: &dyn Host) -> Result<()> {
        match signal {
            // Displays change rarely; these moments catch it without another observer.
            Signal::DidWake | Signal::ScreenUnlocked | Signal::AppActivated { .. } if self.mode != Mode::System => {
                self.read_screens()
            }
            Signal::Timer { .. } => {
                let now = synth::pointer();
                if self.hovered.is_some_and(|last| last != now) && lock(&self.shared).near_edge(now) {
                    self.hover(now, host);
                }
            }
            Signal::Custom { name: "hover", data } => self.hover(point(data)?, host),
            Signal::Custom { name: "open", data } => {
                let at = point(data)?;
                let app = host
                    .options(self.id())
                    .get("app")
                    .and_then(Value::as_str)
                    .filter(|app| !app.is_empty())
                    .map(str::to_owned);
                match (app, &self.lane, view::dock_icon_at(at)) {
                    (Some(app), Some(lane), Some(_)) => lane.run(move || {
                        let opened = apps::launch(&app, true);
                        if opened.is_err() {
                            // The app is gone, so Finder is the better answer.
                            plain_click(at);
                        }
                        opened
                    }),
                    _ => plain_click(at),
                }
            }
            Signal::Custom { name: "press", data } => {
                *lock(&self.windows) = None;
                if let Some(lane) =
                    self.lane.as_ref().filter(|_| point(data).is_ok_and(|at| view::dock_icon_at(at).is_some()))
                {
                    let windows = self.windows.clone();
                    lane.run(move || {
                        *lock(&windows) = Some(events::window_count()?);
                        Ok(())
                    });
                }
            }
            Signal::Custom { name: "click", data } => {
                let (mode, focused, windows) = (self.mode, data.as_bool().unwrap_or(false), self.windows.clone());
                if let Some(lane) = &self.lane {
                    lane.run(move || {
                        if lock(&windows).take().is_some_and(|before| wants_window(mode, focused, before)) {
                            events::new_window(None)?;
                            events::activate()?;
                        }
                        Ok(())
                    });
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn specs(&self) -> Vec<OptionSpec> {
        let all = [
            ("system", "System default"),
            ("new-when-focused", "New window when Finder is already focused"),
            ("always-new", "Always a new window"),
            ("app", "Open another app"),
        ];
        vec![
            spec("click", "Clicking Finder in the Dock", choices("new-when-focused", &all)),
            spec("app", "Other app (Shift+click opens Finder)", Control::App),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::behavior::tests::recorder;
    use nitfix_core::Mods;

    const ICON: (f64, f64) = (50.0, 740.0);

    fn filter(mode: Mode) -> (DockFilter, Arc<Mutex<Vec<&'static str>>>) {
        let shared = Shared {
            screens: vec![Rect { x: 0.0, y: 0.0, width: 1024.0, height: 768.0 }],
            icon: Some(Rect { x: 33.0, y: 712.0, width: 39.0, height: 51.0 }),
        };
        let (post, seen) = recorder();
        (
            DockFilter { mode, shared: Arc::new(Mutex::new(shared)), post, hovered: None, press: None, taken: false },
            seen,
        )
    }

    fn down(at: (f64, f64), mods: Mods) -> Input {
        Input::MouseDown { button: MouseButton::Left, at, mods, clicks: 1 }
    }

    fn up(at: (f64, f64)) -> Input {
        Input::MouseUp { button: MouseButton::Left, at, mods: PLAIN }
    }

    #[test]
    fn another_app_takes_the_whole_click_but_not_with_shift_or_elsewhere() {
        let (mut filter, seen) = filter(Mode::OtherApp);
        assert_eq!(filter.on_input(&down(ICON, PLAIN), None), Verdict::Consume);
        assert_eq!(filter.on_input(&up(ICON), None), Verdict::Consume);
        assert_eq!(filter.on_input(&up(ICON), None), Verdict::Pass);
        for (at, mods) in [(ICON, crate::remap::SHIFT), ((90.0, 740.0), PLAIN), ((50.0, 300.0), PLAIN)] {
            assert_eq!(filter.on_input(&down(at, mods), None), Verdict::Pass);
            assert_eq!(filter.on_input(&up(at), None), Verdict::Pass);
        }
        assert_eq!(*lock(&seen), ["open"]);
    }

    #[test]
    fn other_modes_only_watch_and_ignore_drags() {
        let (mut filter, seen) = filter(Mode::AlwaysNew);
        for end in [ICON, (300.0, 400.0)] {
            assert_eq!(filter.on_input(&down(ICON, PLAIN), Some(FINDER)), Verdict::Pass);
            assert_eq!(filter.on_input(&up(end), Some(FINDER)), Verdict::Pass);
        }
        assert_eq!(filter.on_input(&down((500.0, 300.0), PLAIN), None), Verdict::Pass);
        assert_eq!(*lock(&seen), ["press", "click", "press"]);
    }

    #[test]
    fn finder_opens_the_first_window_itself() {
        assert!(!wants_window(Mode::AlwaysNew, true, 0));
        assert!(wants_window(Mode::AlwaysNew, false, 1));
        assert!(wants_window(Mode::NewWhenFocused, true, 2));
        assert!(!wants_window(Mode::NewWhenFocused, false, 2));
        assert!(!wants_window(Mode::System, true, 2));
    }
}
