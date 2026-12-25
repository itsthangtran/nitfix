//! Clicks on the red, yellow and green window buttons.

use crate::{
    common::{Options, app_list, background},
    desktop,
    window_map::{Button, Window, WindowMap},
};
use anyhow::{Result, bail};
use nitfix_core::{
    Feature, FeatureId, FilterSlot, Host, Input, InputFilter, Invocation, Mods, MouseButton, Output, Signal, Verdict,
    settings::OptionSpec,
};
use nitfix_platform::{Rect, log, overlay, synth};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Act {
    /// The click has no effect.
    Block,
    Hide,
    Minimize,
    Close,
    Fill,
    Fullscreen,
    /// The click also reaches the app.
    Poof,
}

/// What a feature makes of a click. `None` leaves it to the app.
type Rule = fn(&[String], Button, &Window, Mods) -> Option<Act>;

/// Only Option may change what a click means here.
fn option_only(mods: Mods) -> Option<bool> {
    (Mods { option: false, function: false, ..mods } == Mods::default()).then_some(mods.option)
}

fn yellow_hides(_: &[String], button: Button, window: &Window, mods: Mods) -> Option<Act> {
    let option = option_only(mods).filter(|_| button == Button::Minimize && !window.fullscreen)?;
    Some(if option { Act::Minimize } else { Act::Hide })
}

fn green_fills(_: &[String], button: Button, window: &Window, mods: Mods) -> Option<Act> {
    let option = option_only(mods).filter(|_| button == Button::Zoom && !window.fullscreen)?;
    Some(if option { Act::Fullscreen } else { Act::Fill })
}

fn chosen(apps: &[String], button: Button, window: &Window) -> bool {
    button == Button::Close && apps.iter().any(|app| **app == *window.bundle)
}

fn red_blocked(apps: &[String], button: Button, window: &Window, mods: Mods) -> Option<Act> {
    let option = option_only(mods).filter(|_| chosen(apps, button, window))?;
    Some(if option { Act::Close } else { Act::Block })
}

fn red_hides(apps: &[String], button: Button, window: &Window, mods: Mods) -> Option<Act> {
    let option = option_only(mods).filter(|_| chosen(apps, button, window))?;
    if option {
        return Some(Act::Close);
    }
    (window.siblings <= 1).then_some(Act::Hide)
}

fn red_poofs(_: &[String], button: Button, _: &Window, _: Mods) -> Option<Act> {
    (button == Button::Close).then_some(Act::Poof)
}

struct Target {
    act: Act,
    button: Button,
    pid: i32,
    window: u32,
}

struct ButtonFilter {
    map: Arc<WindowMap>,
    apps: Vec<String>,
    rule: Rule,
    post: Box<dyn Fn(&'static str, serde_json::Value) + Send + Sync>,
    pressed: Option<Target>,
}

impl InputFilter for ButtonFilter {
    fn on_input(&mut self, input: &Input, _front: Option<&str>) -> Verdict {
        match input {
            Input::MouseDown { button: MouseButton::Left, at, mods, .. } => {
                self.pressed = self.map.scene().button_at(*at).and_then(|(button, window)| {
                    let act = (self.rule)(&self.apps, button, window, *mods)?;
                    Some(Target { act, button, pid: window.pid, window: window.id })
                });
                self.verdict()
            }
            Input::MouseDragged { button: MouseButton::Left, .. } => self.verdict(),
            Input::MouseUp { button: MouseButton::Left, at, .. } => {
                self.map.touch();
                let verdict = self.verdict();
                // Like a real button, a release somewhere else cancels.
                if let Some(target) = self.pressed.take()
                    && target.act != Act::Block
                    && self
                        .map
                        .scene()
                        .button_at(*at)
                        .is_some_and(|(button, window)| (button, window.id) == (target.button, target.window))
                {
                    (self.post)(
                        "click",
                        json!({"act": target.act, "pid": target.pid, "window": target.window, "at": at}),
                    );
                }
                verdict
            }
            _ => Verdict::Pass,
        }
    }
}

impl ButtonFilter {
    fn verdict(&self) -> Verdict {
        if self.pressed.as_ref().is_some_and(|target| target.act != Act::Poof) {
            Verdict::Consume
        } else {
            Verdict::Pass
        }
    }
}

#[derive(Deserialize)]
struct Click {
    act: Act,
    pid: i32,
    window: u32,
    at: (f64, f64),
}

/// Frames before and after a window was filled, by window.
type Filled = Arc<Mutex<HashMap<u32, (Rect, Rect)>>>;

pub struct TrafficLight {
    id: FeatureId,
    rule: Rule,
    /// Label of the app list, for features that only work in chosen apps.
    list: Option<&'static str>,
    map: Option<Arc<WindowMap>>,
    filled: Filled,
}

pub fn features() -> Vec<Box<dyn Feature>> {
    let feature = |id, rule: Rule, list| {
        Box::new(TrafficLight { id, rule, list, map: None, filled: Filled::default() }) as Box<dyn Feature>
    };
    vec![
        feature(FeatureId::GreenButtonFill, green_fills, None),
        feature(FeatureId::YellowButtonHide, yellow_hides, None),
        feature(FeatureId::RedButtonBlock, red_blocked, Some("Apps whose red button does nothing")),
        feature(FeatureId::RedButtonHide, red_hides, Some("Apps to hide instead of closing the last window")),
        feature(FeatureId::ClosePoof, red_poofs, None),
    ]
}

impl Feature for TrafficLight {
    fn id(&self) -> FeatureId {
        self.id
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        let map = self.map.get_or_insert_with(WindowMap::shared);
        let filter = ButtonFilter {
            map: map.clone(),
            apps: Options::load(host, self.id).apps("apps"),
            rule: self.rule,
            post: host.poster(self.id),
            pressed: None,
        };
        host.add_filter(self.id, FilterSlot::Normal, Box::new(filter));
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
        let Signal::Custom { name: "click", data } = signal else { return Ok(()) };
        let click: Click = serde_json::from_value(data.clone())?;
        if click.act == Act::Poof {
            overlay::poof(click.at);
            return Ok(());
        }
        let (filled, map) = (self.filled.clone(), self.map.clone());
        background(self.id, move || {
            let result = act(&click, &filled);
            if let Some(map) = map {
                map.touch();
            }
            result
        });
        Ok(())
    }

    /// Plays the poof once, at `args.x` and `args.y` or at the pointer.
    fn run(&mut self, invocation: &Invocation, _host: &dyn Host) -> Result<Output> {
        if self.id != FeatureId::ClosePoof {
            bail!("{} is not an action", self.id.slug());
        }
        let number = |key: &str| invocation.args.get(key)?.as_f64();
        overlay::poof(number("x").zip(number("y")).unwrap_or_else(synth::pointer));
        Ok(Output::default())
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        self.list.map(|label| app_list("apps", label)).into_iter().collect()
    }
}

fn act(click: &Click, filled: &Filled) -> Result<()> {
    if click.act == Act::Hide {
        return desktop::hide(click.pid);
    }
    let window = desktop::find_window(click.pid, click.window)?;
    match click.act {
        Act::Minimize => window.set_flag("AXMinimized", true)?,
        Act::Close => desktop::close_window(&window)?,
        Act::Fullscreen => window.set_flag("AXFullScreen", true)?,
        Act::Fill => {
            let frame = window.frame()?;
            let known = filled.lock().map(|filled| filled.get(&click.window).copied()).unwrap_or_default();
            match next_size(frame, desktop::area_for(frame)?, known) {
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
        }
        Act::Hide | Act::Block | Act::Poof => {}
    }
    Ok(())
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
    const YELLOW: (f64, f64) = (135.0, 110.0);
    const GREEN: (f64, f64) = (160.0, 110.0);
    const OPTION: Mods = Mods { option: true, command: false, shift: false, control: false, function: false };

    fn click(
        rule: Rule,
        window: Window,
        down: (f64, f64),
        up: (f64, f64),
        mods: Mods,
    ) -> (Verdict, Verdict, Option<Act>) {
        let (tx, rx) = mpsc::channel();
        let mut filter = ButtonFilter {
            map: WindowMap::fixed(Scene { layers: vec![Layer::Window(window)] }),
            apps: vec!["chat".into()],
            rule,
            post: Box::new(move |_, data| tx.send(data).expect("receiver")),
            pressed: None,
        };
        let button = MouseButton::Left;
        let first = filter.on_input(&Input::MouseDown { button, at: down, mods, clicks: 1 }, None);
        let second = filter.on_input(&Input::MouseUp { button, at: up, mods }, None);
        (first, second, rx.try_recv().ok().map(|data| serde_json::from_value::<Click>(data).expect("click").act))
    }

    #[test]
    fn plain_clicks_change_and_option_brings_the_usual_action() {
        let window = || sample::window(7, "chat", FRAME);
        let taken = |act| (Verdict::Consume, Verdict::Consume, act);
        let plain = Mods::default();
        assert_eq!(click(yellow_hides, window(), YELLOW, YELLOW, plain), taken(Some(Act::Hide)));
        assert_eq!(click(yellow_hides, window(), YELLOW, YELLOW, OPTION), taken(Some(Act::Minimize)));
        assert_eq!(click(green_fills, window(), GREEN, GREEN, plain), taken(Some(Act::Fill)));
        assert_eq!(click(green_fills, window(), GREEN, GREEN, OPTION), taken(Some(Act::Fullscreen)));
        assert_eq!(click(red_blocked, window(), RED, RED, plain), taken(None));
        assert_eq!(click(red_blocked, window(), RED, RED, OPTION), taken(Some(Act::Close)));
        assert_eq!(click(red_hides, window(), RED, RED, plain), taken(Some(Act::Hide)));
        assert_eq!(click(red_poofs, window(), RED, RED, plain), (Verdict::Pass, Verdict::Pass, Some(Act::Poof)));
    }

    #[test]
    fn other_buttons_apps_and_window_states_are_left_alone() {
        let passed = (Verdict::Pass, Verdict::Pass, None);
        let plain = Mods::default();
        assert_eq!(click(yellow_hides, sample::window(7, "chat", FRAME), RED, RED, plain), passed);
        assert_eq!(click(red_blocked, sample::window(7, "mail", FRAME), RED, RED, plain), passed);
        assert_eq!(
            click(red_hides, Window { siblings: 2, ..sample::window(7, "chat", FRAME) }, RED, RED, plain),
            passed
        );
        assert_eq!(
            click(green_fills, Window { fullscreen: true, ..sample::window(7, "chat", FRAME) }, GREEN, GREEN, plain),
            passed
        );
        let command = Mods { command: true, ..plain };
        assert_eq!(click(green_fills, sample::window(7, "chat", FRAME), GREEN, GREEN, command), passed);
    }

    #[test]
    fn releasing_outside_the_button_cancels() {
        let window = sample::window(7, "chat", FRAME);
        assert_eq!(
            click(green_fills, window, GREEN, (300.0, 300.0), Mods::default()),
            (Verdict::Consume, Verdict::Consume, None)
        );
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
