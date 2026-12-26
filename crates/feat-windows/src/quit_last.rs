//! Quits an app once its last window is closed with the red button or Command+W.

use crate::{
    common::{FINDER, background, current_spaces},
    window_map::{Button, Window, WindowMap},
};
use anyhow::Result;
use nitfix_core::{
    Feature, FeatureId, FilterSlot, Host, Input, InputFilter, MouseButton, Signal, Verdict,
    settings::{Control, OptionSpec},
};
use nitfix_platform::{apps, ax::Element, keymap, log, spaces, windows};
use serde_json::{Value, json};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

const ID: FeatureId = FeatureId::QuitOnLastWindow;

#[derive(Default)]
pub struct QuitOnLastWindow {
    map: Option<Arc<WindowMap>>,
}

struct CloseFilter {
    map: Arc<WindowMap>,
    excluded: Vec<String>,
    /// Gets the process and the window, or null after Command+W.
    post: Box<dyn Fn(&'static str, Value) + Send + Sync>,
    pressed: Option<u32>,
}

impl CloseFilter {
    fn counts(&self, window: &Window) -> bool {
        &*window.bundle != FINDER && !self.excluded.iter().any(|app| **app == *window.bundle)
    }

    fn red_button(&self, at: (f64, f64)) -> Option<Window> {
        let scene = self.map.scene();
        let (button, window) = scene.button_at(at)?;
        (button == Button::Close && !window.fullscreen && self.counts(window)).then(|| window.clone())
    }
}

impl InputFilter for CloseFilter {
    fn on_input(&mut self, input: &Input, front: Option<&str>) -> Verdict {
        match input {
            Input::KeyDown(event) if event.mods.command && !event.repeat && event.key == keymap::letter('w') => {
                // Without a window there is nothing to close.
                if let Some(window) = front.and_then(|front| self.map.scene().front_window(front).cloned())
                    && self.counts(&window)
                {
                    (self.post)("closing", json!([window.pid, null]));
                }
            }
            Input::MouseDown { button: MouseButton::Left, at, .. } => {
                self.pressed = self.red_button(*at).map(|window| window.id);
            }
            Input::MouseUp { button: MouseButton::Left, at, .. } => {
                if let Some(pressed) = self.pressed.take()
                    && let Some(window) = self.red_button(*at).filter(|window| window.id == pressed)
                {
                    (self.post)("closing", json!([window.pid, window.id]));
                }
            }
            _ => {}
        }
        Verdict::Pass
    }
}

impl Feature for QuitOnLastWindow {
    fn id(&self) -> FeatureId {
        ID
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        let map = self.map.get_or_insert_with(WindowMap::shared).clone();
        let excluded = serde_json::from_value(host.options(ID)["excluded-apps"].take()).unwrap_or_default();
        let filter = CloseFilter { map, excluded, post: host.poster(ID), pressed: None };
        host.add_filter(ID, FilterSlot::Normal, Box::new(filter));
        keymap::refresh();
        Ok(())
    }

    fn disable(&mut self, _host: &dyn Host) -> Result<()> {
        self.map = None;
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, _host: &dyn Host) -> Result<()> {
        if let Some(map) = &self.map {
            map.signal(signal);
        }
        let Signal::Custom { data, .. } = signal else { return Ok(()) };
        let (pid, window) = serde_json::from_value(data.clone())?;
        background(ID, move || {
            if last_window_closed(pid, window) {
                // The app may have quit by itself.
                if let Err(error) = apps::terminate(pid, false) {
                    log::info(format_args!("{}: {error}", ID.slug()));
                }
            }
            Ok(())
        });
        Ok(())
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![OptionSpec {
            key: "excluded-apps".into(),
            label: "Never quit these apps".into(),
            control: Control::AppList,
        }]
    }
}

#[derive(Debug, PartialEq)]
enum Progress {
    Quit,
    Keep,
    Wait,
}

/// `closed` is `None` for Command+W. `asking` is true while a sheet, such as the save question,
/// holds the window open.
fn progress(windows: &[u32], closed: Option<u32>, asking: bool, waited: Duration) -> Progress {
    const CLOSE: Duration = Duration::from_secs(3);
    const DECIDE: Duration = Duration::from_secs(120);
    if windows.is_empty() {
        return Progress::Quit;
    }
    let gone = closed.is_some_and(|id| !windows.contains(&id));
    if gone || waited >= if asking { DECIDE } else { CLOSE } { Progress::Keep } else { Progress::Wait }
}

fn last_window_closed(pid: i32, closed: Option<u32>) -> bool {
    let start = Instant::now();
    // The next tab takes a moment to appear after its neighbor closed, so none must be seen twice.
    let mut none_before = false;
    loop {
        std::thread::sleep(Duration::from_millis(250));
        let listed = Element::app(pid).windows().ok();
        let asking = listed.iter().flatten().any(|window| {
            window
                .elements("AXChildren")
                .unwrap_or_default()
                .iter()
                .any(|child| child.string("AXRole").is_ok_and(|role| role == "AXSheet"))
        });
        match progress(&open_windows(pid, listed.as_deref()), closed, asking, start.elapsed()) {
            Progress::Quit if none_before => return true,
            Progress::Quit => none_before = true,
            Progress::Keep => return false,
            Progress::Wait => none_before = false,
        }
    }
}

/// `listed` tells whether accessibility knows the window, which it only does for current Spaces.
fn is_open(on_screen: bool, spaces: &[u64], current: &[u64], listed: bool) -> bool {
    !spaces.is_empty() && (on_screen || listed || !spaces.iter().any(|space| current.contains(space)))
}

/// Windows on any Space, also minimized and hidden ones. Leaves out invisible helper windows and
/// closed windows that their app keeps for later.
fn open_windows(pid: i32, listed: Option<&[Element]>) -> Vec<u32> {
    let current = current_spaces();
    // Without an answer every window counts, because an app without windows quits.
    let known: Option<Vec<u32>> = listed.map(|all| all.iter().filter_map(|window| window.window_id().ok()).collect());
    windows::all()
        .iter()
        .filter(|window| {
            window.pid == pid && window.layer == 0 && window.bounds.width >= 50.0 && window.bounds.height >= 50.0
        })
        .filter(|window| {
            let spaces = spaces::of_window(window.id).unwrap_or_default();
            let listed = known.as_ref().is_none_or(|known| known.contains(&window.id));
            is_open(window.on_screen, &spaces, &current, listed)
        })
        .map(|window| window.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window_map::{Layer, Scene, sample};
    use nitfix_core::{KeyEvent, Mods};
    use nitfix_platform::Rect;
    use std::sync::mpsc;

    const FRAME: Rect = Rect { x: 0.0, y: 0.0, width: 500.0, height: 400.0 };
    const RED: (f64, f64) = (10.0, 10.0);

    fn filter(window: Window) -> (CloseFilter, mpsc::Receiver<Value>) {
        let (tx, rx) = mpsc::channel();
        let filter = CloseFilter {
            map: WindowMap::fixed(Scene { layers: vec![Layer::Window(window)] }),
            excluded: vec!["mail".into()],
            post: Box::new(move |_, data| tx.send(data).expect("receiver")),
            pressed: None,
        };
        (filter, rx)
    }

    #[test]
    fn the_red_button_closes_as_usual_and_starts_the_check() {
        let click = |bundle, fullscreen, up| {
            let (mut filter, rx) = filter(Window { fullscreen, ..sample::window(3, bundle, FRAME) });
            let (button, mods) = (MouseButton::Left, Mods::default());
            let down = filter.on_input(&Input::MouseDown { button, at: RED, mods, clicks: 1 }, None);
            let up = filter.on_input(&Input::MouseUp { button, at: up, mods }, None);
            assert_eq!((down, up), (Verdict::Pass, Verdict::Pass));
            rx.try_recv().ok()
        };
        assert_eq!(click("notes", false, RED), Some(json!([3, 3])));
        assert_eq!(click("notes", false, (300.0, 300.0)), None, "released elsewhere");
        assert_eq!(click("notes", true, RED), None);
        assert_eq!(click("mail", false, RED), None);
        assert_eq!(click(FINDER, false, RED), None);
    }

    #[test]
    fn command_w_counts_only_with_a_window_to_close() {
        let (mut filter, rx) = filter(sample::window(3, "notes", FRAME));
        let key = KeyEvent { key: keymap::letter('w'), mods: Mods { command: true, ..Mods::default() }, repeat: false };
        filter.on_input(&Input::KeyDown(key), Some("music"));
        filter.on_input(&Input::KeyDown(KeyEvent { repeat: true, ..key }), Some("notes"));
        assert!(rx.try_recv().is_err());
        assert_eq!(filter.on_input(&Input::KeyDown(key), Some("notes")), Verdict::Pass);
        assert_eq!(rx.try_recv(), Ok(json!([3, null])));
    }

    #[test]
    fn the_app_stays_while_any_window_is_left() {
        let second = Duration::from_secs(1);
        assert_eq!(progress(&[], Some(3), false, second), Progress::Quit);
        assert_eq!(progress(&[4], Some(3), false, second), Progress::Keep);
        assert_eq!(progress(&[3], Some(3), false, second), Progress::Wait);
        assert_eq!(progress(&[3], Some(3), false, second * 4), Progress::Keep);
        assert_eq!(progress(&[3], Some(3), true, second * 4), Progress::Wait);
        assert_eq!(progress(&[3], None, false, second * 4), Progress::Keep);
    }

    #[test]
    fn a_closed_window_that_its_app_keeps_is_not_open() {
        assert!(is_open(true, &[1], &[1], false));
        assert!(is_open(false, &[1], &[1], true), "minimized or hidden");
        assert!(is_open(false, &[7], &[1], false), "on another Space");
        assert!(!is_open(false, &[1], &[1], false), "closed and kept");
        assert!(!is_open(false, &[], &[1], true), "a helper window");
    }
}
