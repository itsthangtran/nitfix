//! Quits an app once its last window is closed with the red button or Command+W.

use crate::{
    common::{FINDER, Options, app_list, background, choice},
    desktop,
    window_map::{Button, Window, WindowMap},
};
use anyhow::Result;
use nitfix_core::{
    Feature, FeatureId, FilterSlot, Host, Input, InputFilter, MouseButton, Signal, Verdict, settings::OptionSpec,
};
use nitfix_platform::{apps, keymap, log};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const ID: FeatureId = FeatureId::QuitOnLastWindow;

type Notice = Arc<dyn Fn(&str) + Send + Sync>;
static ON_COMMAND_W: Mutex<Option<Notice>> = Mutex::new(None);

/// The Command+W guard holds keys back and sends its own later, which no filter sees.
pub fn command_w_sent(bundle: &str) {
    let notice = ON_COMMAND_W.lock().ok().and_then(|notice| notice.clone());
    if let Some(notice) = notice {
        notice(bundle);
    }
}

#[derive(Default)]
pub struct QuitOnLastWindow {
    map: Option<Arc<WindowMap>>,
}

type Post = Arc<dyn Fn(&'static str, Value) + Send + Sync>;

struct CloseFilter {
    map: Arc<WindowMap>,
    excluded: Arc<[String]>,
    right_click: bool,
    post: Post,
    pressed: Option<(MouseButton, u32)>,
}

fn exempt(excluded: &[String], bundle: &str) -> bool {
    bundle == FINDER || excluded.iter().any(|app| app == bundle)
}

/// Reports Command+W only for apps that show a window, because it can only close one of those.
fn command_w(map: &WindowMap, excluded: &[String], post: &Post, bundle: &str) {
    if !exempt(excluded, bundle)
        && let Some(window) = map.scene().front_window(bundle)
    {
        post("closing", json!({"pid": window.pid, "window": null}));
    }
}

impl CloseFilter {
    fn red_button(&self, at: (f64, f64)) -> Option<Window> {
        let scene = self.map.scene();
        let (button, window) = scene.button_at(at)?;
        (button == Button::Close && !window.fullscreen && !exempt(&self.excluded, &window.bundle))
            .then(|| window.clone())
    }

    /// In right-click mode the right button belongs to this feature.
    fn verdict(&self, button: MouseButton) -> Verdict {
        if button == MouseButton::Right { Verdict::Consume } else { Verdict::Pass }
    }
}

impl InputFilter for CloseFilter {
    fn on_input(&mut self, input: &Input, front: Option<&str>) -> Verdict {
        let trigger = if self.right_click { MouseButton::Right } else { MouseButton::Left };
        match input {
            Input::KeyDown(event) if event.mods.command && !event.repeat && event.key == keymap::letter('w') => {
                if let Some(front) = front {
                    command_w(&self.map, &self.excluded, &self.post, front);
                }
                Verdict::Pass
            }
            Input::MouseDown { button, at, .. } if *button == trigger => {
                self.pressed = self.red_button(*at).map(|window| (*button, window.id));
                self.pressed.map_or(Verdict::Pass, |(button, _)| self.verdict(button))
            }
            Input::MouseUp { button, at, .. } if *button == trigger => {
                let Some((button, pressed)) = self.pressed.take() else { return Verdict::Pass };
                if let Some(window) = self.red_button(*at).filter(|window| window.id == pressed) {
                    let name = if self.right_click { "quit" } else { "closing" };
                    (self.post)(name, json!({"pid": window.pid, "window": window.id}));
                }
                self.verdict(button)
            }
            _ => Verdict::Pass,
        }
    }
}

#[derive(Deserialize)]
struct Closing {
    pid: i32,
    /// `None` for Command+W.
    window: Option<u32>,
}

impl Feature for QuitOnLastWindow {
    fn id(&self) -> FeatureId {
        ID
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        let map = self.map.get_or_insert_with(WindowMap::shared).clone();
        let options = Options::load(host, ID);
        let excluded: Arc<[String]> = options.apps("excluded-apps").into();
        let post: Post = host.poster(ID).into();
        let right_click = options.text("quit-trigger", "close") == "right-click";
        if let Ok(mut notice) = ON_COMMAND_W.lock() {
            let (map, excluded, post) = (map.clone(), excluded.clone(), post.clone());
            *notice = Some(Arc::new(move |bundle| command_w(&map, &excluded, &post, bundle)));
        }
        host.add_filter(
            ID,
            FilterSlot::Normal,
            Box::new(CloseFilter { map, excluded, right_click, post, pressed: None }),
        );
        keymap::refresh();
        Ok(())
    }

    fn disable(&mut self, _host: &dyn Host) -> Result<()> {
        if let Ok(mut notice) = ON_COMMAND_W.lock() {
            *notice = None;
        }
        self.map = None;
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, _host: &dyn Host) -> Result<()> {
        if let Some(map) = &self.map {
            map.signal(signal);
        }
        let Signal::Custom { name, data } = signal else { return Ok(()) };
        let closing: Closing = serde_json::from_value(data.clone())?;
        let quit = *name == "quit";
        background(ID, move || {
            if quit || last_window_closed(&closing) {
                // The app may have quit by itself.
                if let Err(error) = apps::terminate(closing.pid, false) {
                    log::info(format_args!("{}: {error}", ID.slug()));
                }
            }
            Ok(())
        });
        Ok(())
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![
            app_list("excluded-apps", "Never quit these apps"),
            choice(
                "quit-trigger",
                "Quit trigger",
                "close",
                &[("close", "Closing the last window"), ("right-click", "Right-click on the red button")],
            ),
        ]
    }
}

#[derive(Debug, PartialEq)]
enum Progress {
    Quit,
    Keep,
    Wait,
}

/// `asking` is true while a sheet, such as the save question, holds the window open.
fn progress(windows: &[u32], closed: Option<u32>, asking: bool, waited: Duration) -> Progress {
    const CLOSE: Duration = Duration::from_secs(3);
    const DECIDE: Duration = Duration::from_secs(120);
    if windows.is_empty() {
        return Progress::Quit;
    }
    let gone = closed.is_some_and(|id| !windows.contains(&id));
    if gone || waited >= if asking { DECIDE } else { CLOSE } { Progress::Keep } else { Progress::Wait }
}

fn last_window_closed(closing: &Closing) -> bool {
    let start = Instant::now();
    // The next tab takes a moment to appear after its neighbor closed, so none must be seen twice.
    let mut none_before = false;
    loop {
        std::thread::sleep(Duration::from_millis(250));
        let windows = desktop::real_windows(closing.pid);
        let asking = desktop::standard_windows(closing.pid).iter().any(|window| {
            window
                .elements("AXChildren")
                .unwrap_or_default()
                .iter()
                .any(|child| child.string("AXRole").is_ok_and(|role| role == "AXSheet"))
        });
        match progress(&windows, closing.window, asking, start.elapsed()) {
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
    use crate::window_map::{Layer, Scene, sample};
    use nitfix_core::{KeyEvent, Mods};
    use nitfix_platform::Rect;
    use std::sync::mpsc;

    const FRAME: Rect = Rect { x: 0.0, y: 0.0, width: 500.0, height: 400.0 };
    const RED: (f64, f64) = (10.0, 10.0);

    fn click(
        bundle: &str,
        fullscreen: bool,
        right_click: bool,
        button: MouseButton,
    ) -> (Verdict, Option<&'static str>) {
        let (tx, rx) = mpsc::channel();
        let window = Window { fullscreen, ..sample::window(3, bundle, FRAME) };
        let mut filter = CloseFilter {
            map: WindowMap::fixed(Scene { layers: vec![Layer::Window(window)] }),
            excluded: vec!["mail".to_owned()].into(),
            right_click,
            post: Arc::new(move |name, _| tx.send(name).expect("receiver")),
            pressed: None,
        };
        filter.on_input(&Input::MouseDown { button, at: RED, mods: Mods::default(), clicks: 1 }, None);
        let verdict = filter.on_input(&Input::MouseUp { button, at: RED, mods: Mods::default() }, None);
        (verdict, rx.try_recv().ok())
    }

    #[test]
    fn the_red_button_closes_as_usual_and_starts_the_check() {
        assert_eq!(click("notes", false, false, MouseButton::Left), (Verdict::Pass, Some("closing")));
        assert_eq!(click("notes", true, false, MouseButton::Left), (Verdict::Pass, None));
        assert_eq!(click("mail", false, false, MouseButton::Left), (Verdict::Pass, None));
        assert_eq!(click(FINDER, false, false, MouseButton::Left), (Verdict::Pass, None));
    }

    #[test]
    fn the_right_click_trigger_leaves_normal_closing_alone() {
        assert_eq!(click("notes", false, true, MouseButton::Right), (Verdict::Consume, Some("quit")));
        assert_eq!(click("notes", false, true, MouseButton::Left), (Verdict::Pass, None));
        assert_eq!(click("mail", false, true, MouseButton::Right), (Verdict::Pass, None));
    }

    #[test]
    fn command_w_counts_only_with_a_window_to_close() {
        let (tx, rx) = mpsc::channel();
        let mut filter = CloseFilter {
            map: WindowMap::fixed(Scene { layers: vec![Layer::Window(sample::window(3, "notes", FRAME))] }),
            excluded: Vec::new().into(),
            right_click: true,
            post: Arc::new(move |name, _| tx.send(name).expect("receiver")),
            pressed: None,
        };
        let key = KeyEvent { key: keymap::letter('w'), mods: Mods { command: true, ..Mods::default() }, repeat: false };
        filter.on_input(&Input::KeyDown(key), Some("music"));
        filter.on_input(&Input::KeyDown(KeyEvent { repeat: true, ..key }), Some("notes"));
        assert!(rx.try_recv().is_err());
        assert_eq!(filter.on_input(&Input::KeyDown(key), Some("notes")), Verdict::Pass);
        assert_eq!(rx.try_recv(), Ok("closing"));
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
