//! A click on the Dock tile of the active app hides it.

use crate::windows::{common::background, dock_map::DockMap};
use anyhow::Result;
use nitfix_core::{
    Feature, FeatureId, Host, Input, InputFilter, Mods, MouseButton, Signal, Synth, Verdict,
    message::{self, Poster},
};
use nitfix_platform::{apps, ax::Element, synth};
use serde::{Deserialize, Serialize};
use std::{
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

const ID: FeatureId = FeatureId::DockClickActiveApp;
const LEFT: MouseButton = MouseButton::Left;
/// A press this long opens the Dock's own menu.
const LONG_PRESS: Duration = Duration::from_millis(350);
/// Movement that turns a press into a drag.
const SLACK: f64 = 4.0;

#[derive(Debug, PartialEq, Serialize, Deserialize)]
enum Message {
    /// Carries the number of the press.
    Pressed(u64),
    Click {
        bundle: String,
        at: (f64, f64),
    },
}

/// A press taken from the Dock until it proves to be a click.
#[derive(Debug, PartialEq)]
struct Press {
    number: u64,
    at: (f64, f64),
    bundle: String,
}

/// Shared by the filter, which sees the button, and the engine, whose timer ends a long press.
#[derive(Default)]
struct Grip {
    press: Option<Press>,
    /// The Dock got its press back from the engine, so the release has to go the same way: the
    /// real one could overtake the press and leave the button stuck.
    returned: bool,
}

type Sender = fn(&[Synth]);

/// Gives a press that turned out long back to the Dock, unless it ended meanwhile.
fn give_back(grip: &Mutex<Grip>, number: u64, send: impl Fn(&[Synth])) {
    let mut grip = lock(grip);
    if let Some(press) = grip.press.take_if(|press| press.number == number) {
        // Sent while the filter waits for the lock, so its release always comes second.
        send(&[Synth::Press { button: LEFT, at: press.at }]);
        grip.returned = true;
    }
}

struct ClickFilter<S = Sender> {
    map: Arc<DockMap>,
    grip: Arc<Mutex<Grip>>,
    send: S,
    count: u64,
    post: Poster<Message>,
}

fn lock(grip: &Mutex<Grip>) -> MutexGuard<'_, Grip> {
    grip.lock().unwrap_or_else(|broken| broken.into_inner())
}

impl<S: Fn(&[Synth]) + Send> InputFilter for ClickFilter<S> {
    fn on_input(&mut self, input: &Input, front: Option<&str>) -> Verdict {
        self.map.observe(input);
        match input {
            Input::MouseDown { button: LEFT, at, mods, .. } => {
                let mut grip = lock(&self.grip);
                *grip = Grip::default();
                let tiles = self.map.tiles();
                let active = |bundle: &str| *mods == Mods::default() && front == Some(bundle);
                let Some(tile) = tiles.at(*at).filter(|tile| active(&tile.bundle)) else { return Verdict::Pass };
                self.count += 1;
                grip.press = Some(Press { number: self.count, at: *at, bundle: tile.bundle.clone() });
                (self.post)(Message::Pressed(self.count));
                Verdict::Consume
            }
            Input::MouseDragged { button: LEFT, at } => {
                let mut grip = lock(&self.grip);
                let Some(held) = &grip.press else { return Verdict::Pass };
                if (at.0 - held.at.0).hypot(at.1 - held.at.1) < SLACK {
                    return Verdict::Consume;
                }
                // Moving or removing a tile stays the Dock's business. The press goes out in place of
                // this event, so it always comes before the real release.
                let at = held.at;
                grip.press = None;
                Verdict::Replace(vec![Synth::Press { button: LEFT, at }])
            }
            Input::MouseUp { button: LEFT, at, .. } => {
                self.map.touch();
                let mut grip = lock(&self.grip);
                if std::mem::take(&mut grip.returned) {
                    (self.send)(&[Synth::Release { button: LEFT, at: *at, mods: Mods::default() }]);
                    return Verdict::Consume;
                }
                let Some(press) = grip.press.take() else { return Verdict::Pass };
                (self.post)(Message::Click { bundle: press.bundle, at: press.at });
                Verdict::Consume
            }
            _ => Verdict::Pass,
        }
    }
}

#[derive(Default)]
pub struct DockClick {
    map: Option<Arc<DockMap>>,
    grip: Arc<Mutex<Grip>>,
}

impl Feature for DockClick {
    fn id(&self) -> FeatureId {
        ID
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        let filter = ClickFilter {
            map: self.map.get_or_insert_with(DockMap::start).clone(),
            grip: self.grip.clone(),
            send: synth::post as Sender,
            count: 0,
            post: message::poster(host, ID),
        };
        lock(&self.grip).press = None;
        host.add_filter(ID, Box::new(filter));
        Ok(())
    }

    fn disable(&mut self, _host: &dyn Host) -> Result<()> {
        self.map = None;
        *lock(&self.grip) = Grip::default();
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        if let Some(map) = &self.map {
            map.signal(signal);
        }
        match signal {
            Signal::Custom(message) => match message::read(message)? {
                Message::Pressed(number) => host.wake_after(ID, LONG_PRESS, number),
                Message::Click { bundle, at } => background(ID, move || hide(&bundle, at)),
            },
            Signal::Timer { token } => give_back(&self.grip, *token, synth::post),
            _ => {}
        }
        Ok(())
    }
}

fn hide(bundle: &str, at: (f64, f64)) -> Result<()> {
    // The app may have quit since the click.
    let Some(app) = apps::find(bundle).into_iter().next() else { return Ok(()) };
    let element = Element::app(app.pid);
    let open = element.windows().unwrap_or_default().iter().any(|window| {
        window.string("AXSubrole").is_ok_and(|kind| kind == "AXStandardWindow")
            && !window.flag("AXMinimized").unwrap_or(false)
    });
    if !open {
        // Without a window the usual click is useful: it restores or opens one.
        synth::post(&[Synth::Click { button: LEFT, at, mods: Mods::default() }]);
        return Ok(());
    }
    // Accessibility hides an app even where `NSRunningApplication` refuses.
    if element.set_flag("AXHidden", true).is_err() {
        apps::hide(app.pid)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nitfix_platform::{Rect, dock::Tile};
    use std::sync::mpsc;

    const AT: (f64, f64) = (500.0, 740.0);

    fn filter<S: Fn(&[Synth])>(grip: Arc<Mutex<Grip>>, send: S) -> (ClickFilter<S>, mpsc::Receiver<Message>) {
        let (tx, rx) = mpsc::channel();
        let frame = Rect { x: AT.0 - 20.0, y: AT.1 - 20.0, width: 40.0, height: 40.0 };
        let filter = ClickFilter {
            map: DockMap::fixed(Tile { bundle: "notes".into(), frame }),
            grip,
            send,
            count: 0,
            post: Box::new(move |message| tx.send(message).expect("receiver")),
        };
        (filter, rx)
    }

    #[test]
    fn a_plain_click_counts_only_on_the_active_app() {
        let click = |at, mods, front| {
            let (mut filter, posted) = filter(Arc::default(), |_: &[Synth]| {});
            let down = filter.on_input(&Input::MouseDown { button: LEFT, at, mods, clicks: 1 }, Some(front));
            let up = filter.on_input(&Input::MouseUp { button: LEFT, at, mods }, Some(front));
            assert_eq!(down, up);
            (down == Verdict::Consume).then(|| posted.try_iter().last().expect("a post"))
        };
        let plain = Mods::default();
        assert_eq!(click(AT, plain, "notes"), Some(Message::Click { bundle: "notes".into(), at: AT }));
        assert_eq!(click(AT, plain, "mail"), None);
        assert_eq!(click(AT, Mods { option: true, ..plain }, "notes"), None);
        assert_eq!(click((AT.0 + 100.0, AT.1), plain, "notes"), None, "beside the tile");
    }

    /// What reaches the Dock, in order: filter verdicts and events sent past the filter.
    fn play(steps: &[(&str, f64)]) -> Vec<Synth> {
        let sent = Mutex::new(Vec::new());
        let send = |events: &[Synth]| sent.lock().expect("events").extend_from_slice(events);
        let grip = Arc::new(Mutex::new(Grip::default()));
        let (mut filter, posted) = filter(grip.clone(), send);
        let button = LEFT;
        for (step, dx) in steps {
            let at = (AT.0 + dx, AT.1);
            let input = match *step {
                "down" => Input::MouseDown { button, at, mods: Mods::default(), clicks: 1 },
                "drag" => Input::MouseDragged { button, at },
                "up" => Input::MouseUp { button, at, mods: Mods::default() },
                _ => {
                    give_back(&grip, 1, send);
                    continue;
                }
            };
            match filter.on_input(&input, Some("notes")) {
                Verdict::Replace(events) => send(&events),
                Verdict::Pass if *step == "up" => send(&[Synth::Release { button, at, mods: Mods::default() }]),
                _ => {}
            }
        }
        drop(posted);
        sent.into_inner().expect("events")
    }

    #[test]
    fn a_press_given_back_to_the_dock_is_always_released_after_it() {
        let button = LEFT;
        let press = Synth::Press { button, at: AT };
        let release = |dx: f64| Synth::Release { button, at: (AT.0 + dx, AT.1), mods: Mods::default() };
        assert_eq!(play(&[("down", 0.0), ("drag", 9.0), ("drag", 30.0), ("up", 30.0)]), [press.clone(), release(30.0)]);
        assert_eq!(play(&[("down", 0.0), ("timer", 0.0), ("up", 0.0)]), [press.clone(), release(0.0)]);
        assert_eq!(play(&[("down", 0.0), ("timer", 0.0), ("drag", 30.0), ("up", 30.0)]), [press, release(30.0)]);
    }

    #[test]
    fn a_timer_after_the_release_or_the_drag_sends_nothing_more() {
        assert_eq!(play(&[("down", 0.0), ("up", 0.0), ("timer", 0.0)]), []);
        assert_eq!(play(&[("down", 0.0), ("drag", 9.0), ("timer", 0.0), ("up", 9.0)]).len(), 2);
        // The next press must not inherit anything.
        assert_eq!(play(&[("down", 0.0), ("timer", 0.0), ("down", 0.0), ("up", 0.0)]).len(), 1);
    }
}
