//! Where every window and its title bar buttons are, kept fresh in the background so input
//! filters can look without asking other apps.

use nitfix_core::Signal;
use nitfix_platform::{
    Rect, apps,
    ax::{Element, Observer},
    log, screens, windows,
};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc, Mutex, Weak,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Close,
    Zoom,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub id: u32,
    pub pid: i32,
    pub bundle: Arc<str>,
    pub frame: Rect,
    pub fullscreen: bool,
    /// Enabled buttons in global coordinates.
    pub buttons: Vec<(Button, Rect)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Layer {
    Window(Window),
    /// A menu, panel or window of an app that is not on the Dock.
    Cover(Rect),
}

/// Everything on screen, front to back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub layers: Vec<Layer>,
}

impl Scene {
    fn window_at(&self, at: (f64, f64)) -> Option<&Window> {
        self.layers.iter().find_map(|layer| match layer {
            Layer::Window(window) if window.frame.contains(at) => Some(Some(window)),
            Layer::Cover(frame) if frame.contains(at) => Some(None),
            _ => None,
        })?
    }

    pub fn button_at(&self, at: (f64, f64)) -> Option<(Button, &Window)> {
        let window = self.window_at(at)?;
        window.buttons.iter().find(|(_, frame)| frame.contains(at)).map(|(button, _)| (*button, window))
    }

    /// The frontmost window of an app.
    pub fn front_window(&self, bundle: &str) -> Option<&Window> {
        self.layers.iter().find_map(|layer| match layer {
            Layer::Window(window) if &*window.bundle == bundle => Some(window),
            _ => None,
        })
    }
}

enum Message {
    /// Something moved, opened or closed; in this app when it is known.
    Changed(Option<i32>),
    /// This app quit.
    Ended(i32),
    Stop,
}

pub struct WindowMap {
    scene: Arc<Mutex<Arc<Scene>>>,
    messages: Sender<Message>,
}

impl WindowMap {
    /// All features share one. It stops with the last of them.
    pub fn shared() -> Arc<Self> {
        static SHARED: Mutex<Weak<WindowMap>> = Mutex::new(Weak::new());
        let mut shared = SHARED.lock().unwrap_or_else(|broken| broken.into_inner());
        if let Some(map) = shared.upgrade() {
            return map;
        }
        let (messages, inbox) = mpsc::channel();
        let scene = Arc::new(Mutex::new(Arc::default()));
        let worker =
            Worker { scene: scene.clone(), messages: messages.clone(), apps: HashMap::new(), absent: HashSet::new() };
        if let Err(error) =
            std::thread::Builder::new().name("nitfix-windows".into()).spawn(move || worker.serve(&inbox))
        {
            log::error(format_args!("windows cannot be tracked: {error}"));
        }
        let map = Arc::new(Self { scene, messages });
        map.touch();
        *shared = Arc::downgrade(&map);
        map
    }

    #[cfg(test)]
    pub fn fixed(scene: Scene) -> Arc<Self> {
        Arc::new(Self { scene: Arc::new(Mutex::new(Arc::new(scene))), messages: mpsc::channel().0 })
    }

    pub fn scene(&self) -> Arc<Scene> {
        self.scene.lock().map(|scene| scene.clone()).unwrap_or_default()
    }

    /// Asks for a fresh look. Cheap enough for input filters.
    pub fn touch(&self) {
        self.send(Message::Changed(None));
    }

    /// Features pass on every signal they get.
    pub fn signal(&self, signal: &Signal) {
        match signal {
            Signal::AppTerminated { pid, .. } => self.send(Message::Ended(*pid)),
            Signal::AppLaunched { pid, .. } | Signal::AppActivated { pid, .. } | Signal::AppHidden { pid, .. } => {
                self.send(Message::Changed(Some(*pid)));
            }
            Signal::DidWake | Signal::ScreenUnlocked => self.touch(),
            _ => {}
        }
    }

    fn send(&self, message: Message) {
        // Fails only when the worker could not start, which is logged.
        let _ = self.messages.send(message);
    }
}

impl Drop for WindowMap {
    fn drop(&mut self) {
        self.send(Message::Stop);
    }
}

/// Buttons relative to their window, so a move needs no new request.
#[derive(Clone)]
struct Details {
    size: (f64, f64),
    buttons: Vec<(Button, Rect)>,
    fullscreen: bool,
}

struct Watched {
    pid: i32,
    bundle: Arc<str>,
    observer: Option<Observer>,
    windows: HashMap<u32, Details>,
    stale: bool,
}

struct Worker {
    scene: Arc<Mutex<Arc<Scene>>>,
    messages: Sender<Message>,
    apps: HashMap<i32, Watched>,
    /// Windows without an app or unknown to accessibility, so they are not asked for again and again.
    absent: HashSet<u32>,
}

/// Windows animate after an event, and a new app needs a moment to answer.
const FOLLOW_UPS: [Duration; 3] = [Duration::from_millis(120), Duration::from_millis(500), Duration::from_millis(1500)];
const PAUSE: Duration = Duration::from_millis(40);

impl Worker {
    fn serve(mut self, inbox: &Receiver<Message>) {
        // Also apps that show no window now, so that their observer tells about the next one.
        for window in windows::all() {
            self.know(window.pid);
        }
        let mut due: Vec<Instant> = Vec::new();
        loop {
            let message = match due.first() {
                None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(at) => inbox.recv_timeout(at.saturating_duration_since(Instant::now())),
            };
            let mut fresh = false;
            let mut next = match message {
                Ok(message) => Some(message),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            while let Some(message) = next {
                fresh = true;
                match message {
                    Message::Stop => return,
                    Message::Changed(Some(pid)) => self.mark(pid),
                    Message::Changed(None) => {}
                    Message::Ended(pid) => {
                        self.apps.remove(&pid);
                    }
                }
                next = inbox.try_recv().ok();
            }
            let now = Instant::now();
            if fresh {
                due = FOLLOW_UPS.iter().map(|delay| now + *delay).collect();
            } else {
                due.retain(|at| *at > now);
                self.apps.values_mut().filter(|app| app.observer.is_none()).for_each(|app| app.stale = true);
                self.absent.clear();
            }
            self.refresh();
            // A dragged window reports every step.
            std::thread::sleep(PAUSE);
        }
    }

    fn mark(&mut self, pid: i32) {
        match self.apps.get_mut(&pid) {
            Some(app) => app.stale = true,
            None => self.know(pid),
        }
    }

    /// Follows an app if it has a Dock icon. Asks by pid, because the list of running apps that
    /// AppKit keeps can be out of date.
    fn know(&mut self, pid: i32) {
        if self.apps.contains_key(&pid) || pid == std::process::id() as i32 {
            return;
        }
        if let Some(app) = apps::get(pid).filter(|app| app.regular) {
            let bundle = app.bundle.into();
            self.apps.insert(pid, Watched { pid, bundle, observer: None, windows: HashMap::new(), stale: true });
        }
    }

    fn refresh(&mut self) {
        let list = windows::on_screen();
        for window in list.iter().filter(|window| window.layer == 0) {
            if self.absent.contains(&window.id) {
                continue;
            }
            self.know(window.pid);
            let Some(app) = self.apps.get_mut(&window.pid) else { continue };
            let size = (window.bounds.width, window.bounds.height);
            app.stale |= app.windows.get(&window.id).is_none_or(|details| details.size != size);
        }
        for app in self.apps.values_mut().filter(|app| app.stale) {
            app.reload(&self.messages);
        }
        let screens: Vec<Rect> =
            screens::all().map(|all| all.iter().map(|screen| screen.frame).collect()).unwrap_or_default();
        let mut layers = Vec::with_capacity(list.len());
        for window in &list {
            if window.owner == "WindowManager" && window.layer > 0 {
                // Mission Control covers everything.
                layers = screens.iter().copied().map(Layer::Cover).collect();
                break;
            }
            if window.alpha <= 0.0 {
                continue;
            }
            if window.owner == "UserNotificationCenter" {
                let alerts = Element::app(window.pid).windows().unwrap_or_default();
                let frames: Vec<Rect> = alerts.iter().filter_map(|alert| alert.frame().ok()).collect();
                layers.extend(alert_covers(window.bounds, &frames).into_iter().map(Layer::Cover));
                continue;
            }
            let known = self.apps.get(&window.pid).filter(|_| window.layer == 0);
            let Some((app, details)) = known.and_then(|app| Some((app, app.windows.get(&window.id)?))) else {
                if window.layer == 0 {
                    self.absent.insert(window.id);
                }
                // The Dock and some utilities keep a clear window over the whole display.
                if window.layer == 0 || !screens.iter().any(|screen| covers(window.bounds, *screen)) {
                    layers.push(Layer::Cover(window.bounds));
                }
                continue;
            };
            let place = |frame: &Rect| Rect { x: frame.x + window.bounds.x, y: frame.y + window.bounds.y, ..*frame };
            layers.push(Layer::Window(Window {
                id: window.id,
                pid: window.pid,
                bundle: app.bundle.clone(),
                frame: window.bounds,
                fullscreen: details.fullscreen,
                buttons: details.buttons.iter().map(|(button, frame)| (*button, place(frame))).collect(),
            }));
        }
        if let Ok(mut scene) = self.scene.lock() {
            *scene = Arc::new(Scene { layers });
        }
    }
}

/// The window of a system alert has a wide clear margin that clicks fall through. Accessibility
/// knows the `visible` frames of all alerts.
fn alert_covers(bounds: Rect, visible: &[Rect]) -> Vec<Rect> {
    let inside: Vec<Rect> = visible.iter().copied().filter(|frame| bounds.contains((frame.x, frame.y))).collect();
    if inside.is_empty() { vec![bounds] } else { inside }
}

fn covers(window: Rect, screen: Rect) -> bool {
    window.width >= screen.width * 0.95 && window.height >= screen.height * 0.9
}

impl Watched {
    fn reload(&mut self, messages: &Sender<Message>) {
        if self.observer.is_none() {
            self.observer = observe(self.pid, messages.clone());
        }
        let Ok(windows) = Element::app(self.pid).windows() else { return };
        self.stale = false;
        self.windows = windows.iter().filter_map(|window| Some((window.window_id().ok()?, read(window)?))).collect();
    }
}

fn observe(pid: i32, messages: Sender<Message>) -> Option<Observer> {
    let observer = Observer::new(pid, move |_, _| {
        let _ = messages.send(Message::Changed(Some(pid)));
    })
    .ok()?;
    // Apps that are still starting refuse these; the next look tries again.
    observer.add(None, "AXWindowCreated").ok()?;
    for name in [
        "AXWindowMoved",
        "AXWindowResized",
        "AXFocusedWindowChanged",
        "AXMainWindowChanged",
        "AXWindowMiniaturized",
        "AXWindowDeminiaturized",
        "AXApplicationHidden",
        "AXApplicationShown",
    ] {
        // Not every app sends all of them.
        let _ = observer.add(None, name);
    }
    Some(observer)
}

fn read(window: &Element) -> Option<Details> {
    let frame = window.frame().ok()?;
    let button = |names: &[&str]| {
        let button = names.iter().find_map(|name| window.element(name).ok())?;
        let place = button.frame().ok()?;
        button.flag("AXEnabled").unwrap_or(true).then_some(Rect { x: place.x - frame.x, y: place.y - frame.y, ..place })
    };
    let buttons =
        [(Button::Close, button(&["AXCloseButton"])), (Button::Zoom, button(&["AXFullScreenButton", "AXZoomButton"]))];
    Some(Details {
        size: (frame.width, frame.height),
        buttons: buttons.into_iter().filter_map(|(button, frame)| Some((button, frame?))).collect(),
        fullscreen: window.flag("AXFullScreen").unwrap_or(false),
    })
}

#[cfg(test)]
pub mod sample {
    use super::*;

    /// A window with its buttons at the top left.
    pub fn window(id: u32, bundle: &str, frame: Rect) -> Window {
        let button = |index: f64| Rect { x: frame.x + 8.0 + index * 23.0, y: frame.y + 8.0, width: 16.0, height: 16.0 };
        Window {
            id,
            pid: id as i32,
            bundle: bundle.into(),
            frame,
            fullscreen: false,
            buttons: vec![(Button::Close, button(0.0)), (Button::Zoom, button(1.0))],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOW: Rect = Rect { x: 0.0, y: 0.0, width: 400.0, height: 300.0 };

    #[test]
    fn a_window_in_front_hides_the_buttons_behind_it() {
        let back = Layer::Window(sample::window(1, "back", LOW));
        let front = Layer::Window(sample::window(2, "front", Rect { x: 12.0, y: 12.0, ..LOW }));
        let scene = Scene { layers: vec![front.clone(), back.clone()] };
        assert_eq!(scene.button_at((9.0, 9.0)).map(|(button, window)| (button, window.id)), Some((Button::Close, 1)));
        assert_eq!(scene.button_at((14.0, 14.0)), None);
        assert_eq!(scene.window_at((14.0, 14.0)).map(|window| window.id), Some(2));
        let scene = Scene { layers: vec![Layer::Cover(LOW), back] };
        assert_eq!(scene.window_at((9.0, 9.0)), None);
        assert_eq!(scene.window_at((900.0, 9.0)), None);
    }

    #[test]
    fn the_clear_margin_of_an_alert_covers_nothing() {
        let bounds = Rect { x: 307.0, y: 43.0, width: 410.0, height: 498.0 };
        let visible = Rect { x: 382.0, y: 118.0, width: 260.0, height: 348.0 };
        let elsewhere = Rect { x: 900.0, ..visible };
        assert_eq!(alert_covers(bounds, &[elsewhere, visible]), [visible]);
        assert_eq!(alert_covers(bounds, &[elsewhere]), [bounds], "accessibility did not answer");
    }

    #[test]
    fn only_display_sized_windows_count_as_clear_overlays() {
        let screen = Rect { width: 1024.0, height: 768.0, ..LOW };
        assert!(covers(screen, screen));
        assert!(!covers(Rect { height: 30.0, ..screen }, screen));
    }
}
