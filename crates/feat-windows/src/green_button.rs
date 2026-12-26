//! The green button fills the screen instead of making a fullscreen Space.

use crate::{
    common::background,
    window_map::{Button, Window, WindowMap},
};
use anyhow::{Result, anyhow};
use nitfix_core::{Feature, FeatureId, FilterSlot, Host, Input, InputFilter, Mods, MouseButton, Signal, Verdict};
use nitfix_platform::{Rect, ax::Element, log, screens};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

const ID: FeatureId = FeatureId::GreenButtonFill;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Click {
    pid: i32,
    window: u32,
    /// Option asks for the usual action.
    fullscreen: bool,
}

/// `None` leaves the click to the app. Only Option may change what it means.
fn click(button: Button, window: &Window, mods: Mods) -> Option<Click> {
    let plain = Mods { option: false, function: false, ..mods } == Mods::default();
    (plain && button == Button::Zoom && !window.fullscreen).then_some(Click {
        pid: window.pid,
        window: window.id,
        fullscreen: mods.option,
    })
}

struct GreenFilter {
    map: Arc<WindowMap>,
    post: Box<dyn Fn(&'static str, Value) + Send + Sync>,
    pressed: Option<Click>,
}

impl InputFilter for GreenFilter {
    fn on_input(&mut self, input: &Input, _front: Option<&str>) -> Verdict {
        match input {
            Input::MouseDown { button: MouseButton::Left, at, mods, .. } => {
                self.pressed =
                    self.map.scene().button_at(*at).and_then(|(button, window)| click(button, window, *mods));
                self.verdict()
            }
            Input::MouseDragged { button: MouseButton::Left, .. } => self.verdict(),
            Input::MouseUp { button: MouseButton::Left, at, .. } => {
                self.map.touch();
                let verdict = self.verdict();
                // Like a real button, a release somewhere else cancels.
                if let Some(pressed) = self.pressed.take()
                    && self
                        .map
                        .scene()
                        .button_at(*at)
                        .is_some_and(|(button, window)| button == Button::Zoom && window.id == pressed.window)
                {
                    (self.post)("click", json!(pressed));
                }
                verdict
            }
            _ => Verdict::Pass,
        }
    }
}

impl GreenFilter {
    fn verdict(&self) -> Verdict {
        if self.pressed.is_some() { Verdict::Consume } else { Verdict::Pass }
    }
}

/// Frames before and after a window was filled, by window.
type Filled = Arc<Mutex<HashMap<u32, (Rect, Rect)>>>;

#[derive(Default)]
pub struct GreenButtonFill {
    map: Option<Arc<WindowMap>>,
    filled: Filled,
}

impl Feature for GreenButtonFill {
    fn id(&self) -> FeatureId {
        ID
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        let map = self.map.get_or_insert_with(WindowMap::shared).clone();
        host.add_filter(ID, FilterSlot::Normal, Box::new(GreenFilter { map, post: host.poster(ID), pressed: None }));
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
        let click: Click = serde_json::from_value(data.clone())?;
        let (filled, map) = (self.filled.clone(), self.map.clone());
        background(ID, move || {
            let result = perform(click, &filled);
            if let Some(map) = map {
                map.touch();
            }
            result
        });
        Ok(())
    }
}

fn perform(click: Click, filled: &Filled) -> Result<()> {
    let window = Element::app(click.pid)
        .windows()?
        .into_iter()
        .find(|window| window.window_id() == Ok(click.window))
        .ok_or_else(|| anyhow!("The window is gone"))?;
    if click.fullscreen {
        window.set_flag("AXFullScreen", true)?;
        return Ok(());
    }
    let frame = window.frame()?;
    let known = filled.lock().map(|filled| filled.get(&click.window).copied()).unwrap_or_default();
    match next_size(frame, area_for(frame)?, known) {
        Next::Fill(area) => {
            window.set_frame(area)?;
            // Terminal and others round to their own steps.
            let reached = window.frame()?;
            if let Ok(mut filled) = filled.lock() {
                filled.insert(click.window, (frame, reached));
            }
        }
        Next::Restore(before) => {
            window.set_frame(before)?;
            if let Ok(mut filled) = filled.lock() {
                filled.remove(&click.window);
            }
        }
        Next::Zoom => {
            if let Err(error) = window.element("AXFullScreenButton")?.perform("AXZoomWindow") {
                log::info(format_args!("the window has no earlier size: {error}"));
            }
        }
    }
    Ok(())
}

/// The usable area of the display that shows most of a window.
fn area_for(frame: Rect) -> Result<Rect> {
    let overlap = |area: &Rect| {
        let width = (frame.x + frame.width).min(area.x + area.width) - frame.x.max(area.x);
        let height = (frame.y + frame.height).min(area.y + area.height) - frame.y.max(area.y);
        width.max(0.0) * height.max(0.0)
    };
    screens::all()?
        .iter()
        .max_by(|a, b| overlap(&a.frame).total_cmp(&overlap(&b.frame)))
        .map(|screen| screen.visible)
        .ok_or_else(|| anyhow!("No display is attached"))
}

#[derive(Debug, PartialEq)]
enum Next {
    Fill(Rect),
    Restore(Rect),
    /// Something else filled the window, so only the app knows its earlier size.
    Zoom,
}

fn next_size(frame: Rect, area: Rect, known: Option<(Rect, Rect)>) -> Next {
    let near = |other: Rect| {
        let far = |a: f64, b: f64| (a - b).abs() > 2.0;
        !(far(frame.x, other.x)
            || far(frame.y, other.y)
            || far(frame.width, other.width)
            || far(frame.height, other.height))
    };
    match known {
        Some((before, reached)) if near(reached) => Next::Restore(before),
        _ if near(area) => Next::Zoom,
        _ => Next::Fill(area),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window_map::{Layer, Scene, sample};
    use std::sync::mpsc;

    const FRAME: Rect = Rect { x: 100.0, y: 100.0, width: 500.0, height: 400.0 };
    const RED: (f64, f64) = (110.0, 110.0);
    const GREEN: (f64, f64) = (133.0, 110.0);

    fn click(fullscreen: bool, down: (f64, f64), up: (f64, f64), mods: Mods) -> (Verdict, Verdict, Option<Click>) {
        let (tx, rx) = mpsc::channel();
        let window = Window { fullscreen, ..sample::window(7, "chat", FRAME) };
        let mut filter = GreenFilter {
            map: WindowMap::fixed(Scene { layers: vec![Layer::Window(window)] }),
            post: Box::new(move |_, data| tx.send(data).expect("receiver")),
            pressed: None,
        };
        let button = MouseButton::Left;
        let first = filter.on_input(&Input::MouseDown { button, at: down, mods, clicks: 1 }, None);
        let second = filter.on_input(&Input::MouseUp { button, at: up, mods }, None);
        (first, second, rx.try_recv().ok().map(|data| serde_json::from_value(data).expect("click")))
    }

    #[test]
    fn a_plain_click_fills_and_option_asks_for_fullscreen() {
        for option in [false, true] {
            let expected = Click { pid: 7, window: 7, fullscreen: option };
            assert_eq!(
                click(false, GREEN, GREEN, Mods { option, ..Mods::default() }),
                (Verdict::Consume, Verdict::Consume, Some(expected))
            );
        }
    }

    #[test]
    fn other_buttons_keys_and_fullscreen_windows_are_left_alone() {
        let passed = (Verdict::Pass, Verdict::Pass, None);
        let plain = Mods::default();
        assert_eq!(click(false, RED, RED, plain), passed);
        assert_eq!(click(true, GREEN, GREEN, plain), passed);
        assert_eq!(click(false, GREEN, GREEN, Mods { command: true, ..plain }), passed);
    }

    #[test]
    fn releasing_outside_the_button_cancels() {
        assert_eq!(click(false, GREEN, (300.0, 300.0), Mods::default()), (Verdict::Consume, Verdict::Consume, None));
    }

    #[test]
    fn filling_twice_restores_and_a_moved_window_fills_again() {
        let area = Rect { x: 0.0, y: 30.0, width: 1000.0, height: 700.0 };
        let reached = Rect { height: 694.0, ..area };
        assert_eq!(next_size(FRAME, area, None), Next::Fill(area));
        assert_eq!(next_size(Rect { height: 695.0, ..area }, area, Some((FRAME, reached))), Next::Restore(FRAME));
        assert_eq!(next_size(FRAME, area, Some((FRAME, reached))), Next::Fill(area));
        assert_eq!(next_size(area, area, None), Next::Zoom);
    }
}
