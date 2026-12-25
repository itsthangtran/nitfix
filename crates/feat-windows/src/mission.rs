//! Keys and clicks on the windows and Spaces that Mission Control shows.

use crate::{
    common::{Options, background, choice},
    desktop::{self, AppAction},
};
use anyhow::{Context, Result, anyhow};
use nitfix_core::{
    Feature, FeatureId, FilterSlot, Host, Input, InputFilter, Key, KeyEvent, Mods, MouseButton, Signal, Verdict,
    settings::OptionSpec,
};
use nitfix_platform::{
    Rect, apps, keymap, log,
    mission_control::{self, Overview, Space, Window},
    synth, windows,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc, Mutex, Weak,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    time::Duration,
};

/// Shared picture of Mission Control and the pointer. Refreshed by its own thread while open.
struct Monitor {
    overview: Arc<Mutex<Overview>>,
    pointer: Mutex<Option<(f64, f64)>>,
    wake: Sender<bool>,
    _watch: mission_control::Watch,
}

impl Monitor {
    fn shared() -> Result<Arc<Self>> {
        static SHARED: Mutex<Weak<Monitor>> = Mutex::new(Weak::new());
        let mut shared = SHARED.lock().unwrap_or_else(|broken| broken.into_inner());
        if let Some(monitor) = shared.upgrade() {
            return Ok(monitor);
        }
        let (wake, woken) = mpsc::channel();
        let overview = Arc::new(Mutex::new(Overview::Closed));
        let on_change = wake.clone();
        let watch = mission_control::watch(move || {
            let _ = on_change.send(true);
        })?;
        let state = overview.clone();
        std::thread::Builder::new().name("nitfix-mission".into()).spawn(move || refresh(&state, &woken))?;
        let monitor = Arc::new(Self { overview, pointer: Mutex::new(None), wake, _watch: watch });
        monitor.touch();
        *shared = Arc::downgrade(&monitor);
        Ok(monitor)
    }

    fn touch(&self) {
        let _ = self.wake.send(true);
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        let _ = self.wake.send(false);
    }
}

fn refresh(state: &Mutex<Overview>, woken: &Receiver<bool>) {
    /// Windows appear a moment after the event and slide until they rest.
    const SETTLE: [u64; 5] = [0, 30, 60, 120, 250];
    const WHILE_OPEN: Duration = Duration::from_millis(300);
    let mut open = false;
    loop {
        let message = if open {
            woken.recv_timeout(WHILE_OPEN)
        } else {
            woken.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        let changed = match message {
            Ok(true) => true,
            Ok(false) | Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => false,
        };
        for delay in &SETTLE[..if changed { SETTLE.len() } else { 1 }] {
            std::thread::sleep(Duration::from_millis(*delay));
            let overview = mission_control::read();
            open = overview != Overview::Closed;
            if let Ok(mut state) = state.lock() {
                *state = overview;
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Act {
    Close(u32),
    Minimize(u32),
    Quit(u32),
    Hide(u32),
    /// Bring the window forward and leave Mission Control.
    Select(u32),
    /// Highlight what lies at this point by moving the pointer there.
    Point(f64, f64),
    RemoveSpace {
        display: u32,
        index: usize,
    },
}

type WindowAct = fn(u32) -> Act;

fn window_act(name: &str) -> Option<WindowAct> {
    Some(match name {
        "close" => Act::Close,
        "minimize" => Act::Minimize,
        "quit" => Act::Quit,
        "hide" => Act::Hide,
        _ => return None,
    })
}

/// What one feature reacts to.
#[derive(Clone, Default)]
struct Bindings {
    /// A letter with Command.
    letter: Option<(char, WindowAct)>,
    right: Option<WindowAct>,
    middle: Option<WindowAct>,
    arrows: bool,
    spaces: bool,
}

#[derive(Debug, PartialEq)]
enum Decision {
    Pass,
    /// Not for the app behind Mission Control, even when nothing happens.
    Swallow,
    Act(Act),
}

const RETURN: Key = Key(36);
const ENTER: Key = Key(76);

fn arrow(key: Key) -> Option<(f64, f64)> {
    Some(match key.0 {
        123 => (-1.0, 0.0),
        124 => (1.0, 0.0),
        125 => (0.0, 1.0),
        126 => (0.0, -1.0),
        _ => return None,
    })
}

impl Bindings {
    fn decide(&self, windows: &[Window], spaces: &[Space], pointer: (f64, f64), input: &Input) -> Decision {
        let hovered = windows.iter().find(|window| window.frame.contains(pointer));
        let on_window = |act: WindowAct| hovered.map_or(Decision::Swallow, |window| Decision::Act(act(window.id)));
        match input {
            Input::KeyDown(KeyEvent { key, mods, repeat }) => {
                let command = Mods { command: true, ..Mods::default() };
                if let Some((letter, act)) = self.letter
                    && *mods == command
                    && *key == keymap::letter(letter)
                {
                    return if *repeat { Decision::Swallow } else { on_window(act) };
                }
                if !self.arrows || *mods != Mods::default() {
                    return Decision::Pass;
                }
                if matches!(*key, RETURN | ENTER) {
                    return hovered.map_or(Decision::Pass, |window| Decision::Act(Act::Select(window.id)));
                }
                let Some(direction) = arrow(*key) else { return Decision::Pass };
                neighbour(windows, hovered, pointer, direction).map_or(Decision::Swallow, |window| {
                    let (x, y) = window.frame.center();
                    Decision::Act(Act::Point(x, y))
                })
            }
            Input::MouseUp { button: button @ (MouseButton::Right | MouseButton::Middle), .. } => {
                if let Some(space) = thumbnail_at(spaces, pointer) {
                    let remove = self.spaces && *button == MouseButton::Right && space.removable;
                    return if remove {
                        Decision::Act(Act::RemoveSpace { display: space.display, index: space.index })
                    } else {
                        Decision::Pass
                    };
                }
                let act = if *button == MouseButton::Right { self.right } else { self.middle };
                act.filter(|_| hovered.is_some()).map_or(Decision::Pass, on_window)
            }
            _ => Decision::Pass,
        }
    }
}

/// While the bar shows only names, macOS still reports thumbnails at full size, so they overlap.
fn thumbnail_at(spaces: &[Space], (x, y): (f64, f64)) -> Option<&Space> {
    let distance = |space: &&Space| (space.frame.center().0 - x).abs();
    let under = spaces.iter().filter(|space| space.frame.contains((x, y)));
    under.min_by(|a, b| distance(a).total_cmp(&distance(b)))
}

/// The closest window in a direction. Being off to the side counts more than being far away.
/// Without a highlighted window the search starts at the pointer.
fn neighbour<'a>(
    windows: &'a [Window],
    current: Option<&Window>,
    pointer: (f64, f64),
    (dx, dy): (f64, f64),
) -> Option<&'a Window> {
    let from = current.map_or(pointer, |window| window.frame.center());
    let cost = |frame: Rect| {
        let (x, y) = frame.center();
        let (x, y) = (x - from.0, y - from.1);
        let ahead = x * dx + y * dy;
        let aside = (x * dy).abs() + (y * dx).abs();
        (ahead > 1.0).then_some(ahead + aside * 2.0)
    };
    let others = || windows.iter().filter(|window| current.is_none_or(|current| current.id != window.id));
    let best = others()
        .filter_map(|window| Some((window, cost(window.frame)?)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(window, _)| window);
    // The first arrow always highlights something.
    best.or_else(|| if current.is_none() { others().next() } else { None })
}

struct MissionFilter {
    monitor: Arc<Monitor>,
    bindings: Bindings,
    post: Box<dyn Fn(&'static str, Value) + Send + Sync>,
    /// A mouse button whose release belongs to this filter.
    pressed: Option<MouseButton>,
}

impl InputFilter for MissionFilter {
    fn on_input(&mut self, input: &Input, _front: Option<&str>) -> Verdict {
        let mut pointer = self.monitor.pointer.lock().unwrap_or_else(|broken| broken.into_inner());
        if let Input::MouseMoved { at }
        | Input::MouseDragged { at, .. }
        | Input::MouseDown { at, .. }
        | Input::MouseUp { at, .. }
        | Input::Scroll { at, .. } = input
        {
            *pointer = Some(*at);
        }
        let overview = self.monitor.overview.lock().unwrap_or_else(|broken| broken.into_inner());
        let Overview::MissionControl { windows, spaces } = &*overview else {
            self.pressed = None;
            return Verdict::Pass;
        };
        let at = *pointer.get_or_insert_with(synth::pointer);
        // A press is held back when its release will do something.
        let probe = match input {
            Input::MouseDown { button, at, mods, .. } => &Input::MouseUp { button: *button, at: *at, mods: *mods },
            other => other,
        };
        let decision = self.bindings.decide(windows, spaces, at, probe);
        if let Input::MouseDown { button, .. } = input {
            self.pressed = (decision != Decision::Pass).then_some(*button);
            return if self.pressed.is_some() { Verdict::Consume } else { Verdict::Pass };
        }
        if let Input::MouseUp { button, .. } = input
            && self.pressed.take_if(|pressed| *pressed == *button).is_none()
        {
            return Verdict::Pass;
        }
        match decision {
            Decision::Pass if matches!(input, Input::MouseUp { .. }) => Verdict::Consume,
            Decision::Pass => Verdict::Pass,
            Decision::Swallow => Verdict::Consume,
            Decision::Act(act) => {
                if let Act::Point(x, y) = act {
                    *pointer = Some((x, y));
                }
                (self.post)("act", json!(act));
                Verdict::Consume
            }
        }
    }
}

pub struct MissionControl {
    id: FeatureId,
    monitor: Option<Arc<Monitor>>,
}

pub fn features() -> Vec<Box<dyn Feature>> {
    [
        FeatureId::MissionControlClose,
        FeatureId::MissionControlMinimize,
        FeatureId::MissionControlQuit,
        FeatureId::MissionControlHide,
        FeatureId::MissionControlArrows,
        FeatureId::MissionControlCloseSpace,
    ]
    .into_iter()
    .map(|id| Box::new(MissionControl { id, monitor: None }) as Box<dyn Feature>)
    .collect()
}

impl MissionControl {
    fn bindings(&self, options: &Options) -> Bindings {
        let letter = |letter, act: WindowAct| Bindings { letter: Some((letter, act)), ..Bindings::default() };
        match self.id {
            FeatureId::MissionControlClose => Bindings {
                right: window_act(options.text("right-click", "close")),
                middle: window_act(options.text("middle-click", "none")),
                ..letter('w', Act::Close)
            },
            FeatureId::MissionControlMinimize => letter('m', Act::Minimize),
            FeatureId::MissionControlQuit => letter('q', Act::Quit),
            FeatureId::MissionControlHide => letter('h', Act::Hide),
            FeatureId::MissionControlArrows => Bindings { arrows: true, ..Bindings::default() },
            _ => Bindings { spaces: true, ..Bindings::default() },
        }
    }
}

impl Feature for MissionControl {
    fn id(&self) -> FeatureId {
        self.id
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        let monitor = match &self.monitor {
            Some(monitor) => monitor.clone(),
            None => self.monitor.insert(Monitor::shared()?).clone(),
        };
        keymap::refresh();
        let bindings = self.bindings(&Options::load(host, self.id));
        host.add_filter(
            self.id,
            FilterSlot::Normal,
            Box::new(MissionFilter { monitor, bindings, post: host.poster(self.id), pressed: None }),
        );
        Ok(())
    }

    fn disable(&mut self, _host: &dyn Host) -> Result<()> {
        self.monitor = None;
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, _host: &dyn Host) -> Result<()> {
        let Signal::Custom { name: "act", data } = signal else { return Ok(()) };
        let act: Act = serde_json::from_value(data.clone())?;
        let monitor = self.monitor.clone();
        background(self.id, move || {
            let result = perform(&act);
            if let Some(monitor) = monitor {
                monitor.touch();
            }
            result
        });
        Ok(())
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        if self.id != FeatureId::MissionControlClose {
            return Vec::new();
        }
        let choices = [
            ("close", "Close the window"),
            ("minimize", "Minimize the window"),
            ("quit", "Quit the app"),
            ("hide", "Hide the app"),
            ("none", "Nothing"),
        ];
        vec![
            choice("right-click", "Right-click", "close", &choices),
            choice("middle-click", "Middle-click", "none", &choices),
        ]
    }
}

fn perform(act: &Act) -> Result<()> {
    match act {
        Act::Select(window) => mission_control::select(*window),
        Act::Point(x, y) => {
            synth::move_pointer((*x, *y));
            Ok(())
        }
        Act::RemoveSpace { display, index } => {
            let Overview::MissionControl { spaces, .. } = mission_control::read() else { return Ok(()) };
            let space = spaces.iter().find(|space| (space.display, space.index) == (*display, *index));
            mission_control::remove(space.context("The Space is no longer shown")?)
        }
        Act::Close(window) => desktop::close_window(&desktop::find_window(owner(*window)?, *window)?),
        Act::Minimize(window) => Ok(desktop::find_window(owner(*window)?, *window)?.set_flag("AXMinimized", true)?),
        Act::Quit(window) => app_of(*window).and_then(|app| AppAction::Quit.perform(&app)),
        Act::Hide(window) => desktop::hide(owner(*window)?),
    }
}

fn owner(window: u32) -> Result<i32> {
    windows::all()
        .iter()
        .find(|other| other.id == window)
        .map(|window| window.pid)
        .ok_or_else(|| anyhow!("The window is gone"))
}

fn app_of(window: u32) -> Result<apps::App> {
    let pid = owner(window)?;
    log::info(format_args!("asking process {pid} to quit from Mission Control"));
    apps::running().into_iter().find(|app| app.pid == pid).ok_or_else(|| anyhow!("The app is no longer running"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: u32, x: f64, y: f64) -> Window {
        Window { id, bundle: "app".into(), frame: Rect { x, y, width: 100.0, height: 80.0 } }
    }

    /// 1 2
    /// 3 4
    fn grid() -> Vec<Window> {
        vec![window(1, 0.0, 200.0), window(2, 200.0, 210.0), window(3, 0.0, 400.0), window(4, 200.0, 400.0)]
    }

    fn spaces() -> Vec<Space> {
        let space = |index, removable| Space {
            display: 1,
            index,
            title: String::new(),
            frame: Rect { x: index as f64 * 150.0, y: 0.0, width: 140.0, height: 100.0 },
            removable,
        };
        vec![space(0, true), space(1, false)]
    }

    fn key(key: Key, command: bool) -> Input {
        Input::KeyDown(KeyEvent { key, mods: Mods { command, ..Mods::default() }, repeat: false })
    }

    fn feature(id: FeatureId, options: Value) -> Bindings {
        MissionControl { id, monitor: None }.bindings(&Options::from(options))
    }

    #[test]
    fn shortcuts_act_on_the_window_under_the_pointer() {
        let close = feature(FeatureId::MissionControlClose, Value::Null);
        let over_two = (250.0, 250.0);
        assert_eq!(
            close.decide(&grid(), &spaces(), over_two, &key(keymap::letter('w'), true)),
            Decision::Act(Act::Close(2))
        );
        assert_eq!(close.decide(&grid(), &spaces(), over_two, &key(keymap::letter('w'), false)), Decision::Pass);
        assert_eq!(close.decide(&grid(), &spaces(), over_two, &key(keymap::letter('q'), true)), Decision::Pass);
        // Never close the window behind Mission Control.
        assert_eq!(
            close.decide(&grid(), &spaces(), (900.0, 700.0), &key(keymap::letter('w'), true)),
            Decision::Swallow
        );
    }

    #[test]
    fn mouse_buttons_follow_their_options() {
        let up = |button| Input::MouseUp { button, at: (50.0, 250.0), mods: Mods::default() };
        let decide = |options, button| {
            feature(FeatureId::MissionControlClose, options).decide(&grid(), &spaces(), (50.0, 250.0), &up(button))
        };
        assert_eq!(decide(Value::Null, MouseButton::Right), Decision::Act(Act::Close(1)));
        assert_eq!(decide(Value::Null, MouseButton::Middle), Decision::Pass);
        assert_eq!(decide(json!({"right-click": "none"}), MouseButton::Right), Decision::Pass);
        assert_eq!(decide(json!({"middle-click": "quit"}), MouseButton::Middle), Decision::Act(Act::Quit(1)));
    }

    #[test]
    fn right_clicking_a_space_removes_it_unless_it_is_the_last() {
        let bindings = feature(FeatureId::MissionControlCloseSpace, Value::Null);
        let click = |x: f64| {
            bindings.decide(
                &grid(),
                &spaces(),
                (x, 50.0),
                &Input::MouseUp { button: MouseButton::Right, at: (x, 50.0), mods: Mods::default() },
            )
        };
        assert_eq!(click(20.0), Decision::Act(Act::RemoveSpace { display: 1, index: 0 }));
        assert_eq!(click(170.0), Decision::Pass);
    }

    #[test]
    fn overlapping_thumbnails_give_the_space_whose_name_is_clicked() {
        let mut spaces = spaces();
        // As reported while the bar is small.
        spaces[0].frame = Rect { x: 348.0, y: -97.0, width: 150.0, height: 129.0 };
        spaces[1].frame = Rect { x: 436.0, y: -97.0, width: 150.0, height: 129.0 };
        assert_eq!(thumbnail_at(&spaces, (450.0, 20.0)).map(|space| space.index), Some(0));
        assert_eq!(thumbnail_at(&spaces, (490.0, 20.0)).map(|space| space.index), Some(1));
        assert!(thumbnail_at(&spaces, (490.0, 60.0)).is_none());
    }

    #[test]
    fn arrows_walk_the_grid_and_return_selects() {
        let arrows = feature(FeatureId::MissionControlArrows, Value::Null);
        let go = |at, code| arrows.decide(&grid(), &spaces(), at, &key(Key(code), false));
        let (one, two, four) = ((50.0, 240.0), (250.0, 250.0), (250.0, 440.0));
        assert_eq!(go(one, 124), Decision::Act(Act::Point(two.0, two.1)));
        assert_eq!(go(two, 125), Decision::Act(Act::Point(four.0, four.1)));
        assert_eq!(go(two, 124), Decision::Swallow);
        assert_eq!(go((900.0, 700.0), 123), Decision::Act(Act::Point(four.0, four.1)));
        assert_eq!(go(four, 36), Decision::Act(Act::Select(4)));
        assert_eq!(go((900.0, 700.0), 36), Decision::Pass);
        assert_eq!(arrows.decide(&grid(), &spaces(), one, &key(Key(124), true)), Decision::Pass);
    }
}
