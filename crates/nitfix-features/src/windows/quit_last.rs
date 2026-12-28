//! Quits an app once its last window is closed with the red button or Command+W.

use crate::windows::{
    common::{FINDER, background, open_windows},
    window_map::{Button, Window, WindowMap},
};
use anyhow::Result;
use nitfix_core::{
    Feature, FeatureId, Host, Input, InputFilter, MouseButton, Signal, Verdict,
    message::{self, Poster},
    settings::{Control, OptionSpec},
};
use nitfix_platform::{apps, ax::Element, keymap, log};
use serde::{Deserialize, Serialize};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

const ID: FeatureId = FeatureId::QuitOnLastWindow;

#[derive(Default)]
pub struct QuitOnLastWindow {
    map: Option<Arc<WindowMap>>,
}

/// A window is about to close.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Closing {
    pid: i32,
    /// `None` after Command+W.
    window: Option<u32>,
}

struct CloseFilter {
    map: Arc<WindowMap>,
    excluded: Vec<String>,
    post: Poster<Closing>,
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
                    (self.post)(Closing { pid: window.pid, window: None });
                }
            }
            Input::MouseDown { button: MouseButton::Left, at, .. } => {
                self.pressed = self.red_button(*at).map(|window| window.id);
            }
            Input::MouseUp { button: MouseButton::Left, at, .. } => {
                if let Some(pressed) = self.pressed.take()
                    && let Some(window) = self.red_button(*at).filter(|window| window.id == pressed)
                {
                    (self.post)(Closing { pid: window.pid, window: Some(window.id) });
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
        let filter = CloseFilter { map, excluded, post: message::poster(host, ID), pressed: None };
        host.add_filter(ID, Box::new(filter));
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
        let Signal::Custom(message) = signal else { return Ok(()) };
        let Closing { pid, window } = message::read(message)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::windows::window_map::{Layer, Scene, sample};
    use nitfix_core::{KeyEvent, Mods};
    use nitfix_platform::Rect;
    use std::sync::mpsc;

    const FRAME: Rect = Rect { x: 0.0, y: 0.0, width: 500.0, height: 400.0 };
    const RED: (f64, f64) = (10.0, 10.0);

    fn filter(window: Window) -> (CloseFilter, mpsc::Receiver<Closing>) {
        let (tx, rx) = mpsc::channel();
        let filter = CloseFilter {
            map: WindowMap::fixed(Scene { layers: vec![Layer::Window(window)] }),
            excluded: vec!["mail".into()],
            post: Box::new(move |closing| tx.send(closing).expect("receiver")),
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
        assert_eq!(click("notes", false, RED), Some(Closing { pid: 3, window: Some(3) }));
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
        assert_eq!(rx.try_recv(), Ok(Closing { pid: 3, window: None }));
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
}
