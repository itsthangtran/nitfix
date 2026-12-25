//! Clicks on Dock tiles.

use crate::{
    common::{Options, background, choice, switch},
    desktop::{self, AppAction},
    dock_map::DockMap,
};
use anyhow::{Context, Result, anyhow};
use nitfix_core::{
    Feature, FeatureId, FilterSlot, Host, Input, InputFilter, Mods, MouseButton, Signal, Synth, Verdict,
    settings::OptionSpec,
};
use nitfix_platform::{
    apps::{self, App},
    dock::{self, Tile},
    keymap, synth,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const FINDER: &str = crate::common::FINDER;
/// A press this long opens the Dock's own menu.
const LONG_PRESS: Duration = Duration::from_millis(350);
/// Movement that turns a press into a drag.
const SLACK: f64 = 4.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Act {
    /// The tile of the active app.
    Active(String),
    Middle {
        bundle: String,
        force: bool,
    },
    NewWindow(String),
    OpenFolder(PathBuf),
    ShowStack(PathBuf),
    /// The Dock handles the click; afterwards all windows come back.
    Restore(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Active { restore_all: bool },
    Middle { quits: bool },
    Shift,
    Folder,
}

#[derive(Debug, PartialEq)]
enum Decision {
    Pass,
    /// Take the click and do this instead.
    Take(Act),
    /// Let the click through and do this too.
    Follow(Act),
    /// Hand the Dock another click.
    Replace(Synth),
}

const NONE: Mods = Mods { command: false, shift: false, option: false, control: false, function: false };
const OPTION: Mods = Mods { option: true, ..NONE };
const SHIFT: Mods = Mods { shift: true, ..NONE };

fn is_smart_folder(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "savedSearch")
}

fn decide(kind: Kind, tile: &Tile, button: MouseButton, mods: Mods, at: (f64, f64), front: Option<&str>) -> Decision {
    match (kind, tile, button) {
        (Kind::Active { restore_all }, Tile::App { bundle, running: true }, MouseButton::Left) if mods == NONE => {
            if front == Some(bundle) {
                Decision::Take(Act::Active(bundle.clone()))
            } else if restore_all {
                Decision::Follow(Act::Restore(bundle.clone()))
            } else {
                Decision::Pass
            }
        }
        (Kind::Middle { quits }, Tile::App { bundle, running: true }, MouseButton::Middle)
            if mods == NONE || mods == OPTION =>
        {
            Decision::Take(Act::Middle { bundle: bundle.clone(), force: quits && mods == OPTION })
        }
        (Kind::Shift, Tile::App { bundle, running: true }, MouseButton::Left) if mods == SHIFT => {
            Decision::Take(Act::NewWindow(bundle.clone()))
        }
        (Kind::Folder, Tile::Folder { path }, _) if !is_smart_folder(path) => match (button, mods) {
            (MouseButton::Left, NONE) => Decision::Take(Act::OpenFolder(path.clone())),
            (MouseButton::Right, NONE) => Decision::Take(Act::ShowStack(path.clone())),
            (MouseButton::Right, OPTION) => Decision::Replace(Synth::Click { button, at, mods: NONE }),
            _ => Decision::Pass,
        },
        _ => Decision::Pass,
    }
}

/// A press taken from the Dock until it proves to be a click.
#[derive(Debug, PartialEq)]
struct Press {
    number: u64,
    button: MouseButton,
    at: (f64, f64),
    act: Act,
}

struct ClickFilter {
    kind: Kind,
    map: Arc<DockMap>,
    press: Arc<Mutex<Option<Press>>>,
    count: u64,
    /// The release of a replaced press.
    swallow: Option<MouseButton>,
    post: Box<dyn Fn(&'static str, Value) + Send + Sync>,
}

impl ClickFilter {
    fn down(&mut self, button: MouseButton, at: (f64, f64), mods: Mods, front: Option<&str>) -> Verdict {
        let tiles = self.map.tiles();
        let Some(item) = tiles.at(at) else { return Verdict::Pass };
        match decide(self.kind, &item.tile, button, mods, at, front) {
            Decision::Pass => Verdict::Pass,
            Decision::Follow(act) => {
                (self.post)("act", json!([act, at]));
                Verdict::Pass
            }
            Decision::Replace(click) => {
                self.swallow = Some(button);
                Verdict::Replace(vec![click])
            }
            Decision::Take(act) => {
                self.count += 1;
                if button == MouseButton::Left {
                    (self.post)("pressed", json!(self.count));
                }
                *lock(&self.press) = Some(Press { number: self.count, button, at, act });
                Verdict::Consume
            }
        }
    }
}

fn lock(press: &Mutex<Option<Press>>) -> std::sync::MutexGuard<'_, Option<Press>> {
    press.lock().unwrap_or_else(|broken| broken.into_inner())
}

impl InputFilter for ClickFilter {
    fn on_input(&mut self, input: &Input, front: Option<&str>) -> Verdict {
        self.map.observe(input);
        match input {
            Input::MouseDown { button, at, mods, .. } => self.down(*button, *at, *mods, front),
            Input::MouseDragged { button, at } => {
                let mut press = lock(&self.press);
                let Some(held) = press.as_ref().filter(|held| held.button == *button) else { return Verdict::Pass };
                if (at.0 - held.at.0).hypot(at.1 - held.at.1) < SLACK {
                    return Verdict::Consume;
                }
                // Moving or removing a tile stays the Dock's business.
                if let Some(held) = press.take().filter(|held| held.button == MouseButton::Left) {
                    (self.post)("give-back", json!(held.at));
                }
                Verdict::Consume
            }
            Input::MouseUp { button, .. } => {
                self.map.touch();
                if self.swallow.take_if(|swallow| swallow == button).is_some() {
                    return Verdict::Consume;
                }
                let press = lock(&self.press).take_if(|press| press.button == *button);
                let Some(press) = press else { return Verdict::Pass };
                (self.post)("act", json!([press.act, press.at]));
                Verdict::Consume
            }
            _ => Verdict::Pass,
        }
    }
}

pub struct DockClick {
    id: FeatureId,
    map: Option<Arc<DockMap>>,
    press: Arc<Mutex<Option<Press>>>,
    action: AppAction,
    restore_all: bool,
}

pub fn features() -> Vec<Box<dyn Feature>> {
    [
        FeatureId::DockClickActiveApp,
        FeatureId::DockMiddleClick,
        FeatureId::DockShiftClickWindow,
        FeatureId::DockFolderOpensFinder,
    ]
    .into_iter()
    .map(|id| {
        Box::new(DockClick { id, map: None, press: Arc::default(), action: AppAction::Hide, restore_all: false })
            as Box<dyn Feature>
    })
    .collect()
}

impl Feature for DockClick {
    fn id(&self) -> FeatureId {
        self.id
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        let options = Options::load(host, self.id);
        let default = if self.id == FeatureId::DockMiddleClick { AppAction::Quit } else { AppAction::Hide };
        self.action = serde_json::from_value(options.get("action").clone()).unwrap_or(default);
        self.restore_all = options.flag("unminimize-all", false);
        *lock(&self.press) = None;
        let kind = match self.id {
            FeatureId::DockClickActiveApp => Kind::Active { restore_all: self.restore_all },
            FeatureId::DockMiddleClick => Kind::Middle { quits: self.action == AppAction::Quit },
            FeatureId::DockShiftClickWindow => Kind::Shift,
            _ => Kind::Folder,
        };
        if kind == Kind::Shift {
            keymap::refresh();
        }
        let map = self.map.get_or_insert_with(DockMap::shared).clone();
        let filter =
            ClickFilter { kind, map, press: self.press.clone(), count: 0, swallow: None, post: host.poster(self.id) };
        host.add_filter(self.id, FilterSlot::Normal, Box::new(filter));
        Ok(())
    }

    fn disable(&mut self, _host: &dyn Host) -> Result<()> {
        self.map = None;
        *lock(&self.press) = None;
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        if let Some(map) = &self.map {
            map.signal(signal);
        }
        match signal {
            Signal::Custom { name: "pressed", data } => {
                host.wake_after(self.id, LONG_PRESS, data.as_u64().unwrap_or_default())
            }
            Signal::Timer { token } => {
                let held = lock(&self.press).take_if(|press| press.number == *token);
                if let Some(held) = held {
                    dock::press_down(held.at);
                }
            }
            Signal::Custom { name: "give-back", data } => dock::press_down(serde_json::from_value(data.clone())?),
            Signal::Custom { name: "act", data } => {
                let (act, at): (Act, (f64, f64)) = serde_json::from_value(data.clone())?;
                let (action, restore_all, map) = (self.action, self.restore_all, self.map.clone());
                background(self.id, move || perform(act, at, action, restore_all, map.as_deref()));
            }
            _ => {}
        }
        Ok(())
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        let (hide, minimize, cycle) =
            (("hide", "Hide the app"), ("minimize", "Minimize its windows"), ("cycle", "Cycle through its windows"));
        match self.id {
            FeatureId::DockClickActiveApp => vec![
                choice("action", "Action", "hide", &[hide, minimize, cycle]),
                switch("unminimize-all", "Unminimize all windows instead of one when clicking a minimized app", false),
            ],
            FeatureId::DockMiddleClick => {
                vec![choice("action", "Action", "quit", &[("quit", "Quit the app"), hide, minimize, cycle])]
            }
            _ => Vec::new(),
        }
    }
}

fn app(bundle: &str) -> Result<App> {
    apps::find(bundle).into_iter().next().ok_or_else(|| anyhow!("{bundle} is no longer running"))
}

fn perform(act: Act, at: (f64, f64), action: AppAction, restore_all: bool, map: Option<&DockMap>) -> Result<()> {
    match act {
        Act::Active(bundle) => {
            let app = app(&bundle)?;
            if !desktop::open_windows(app.pid).is_empty() {
                return action.perform(&app);
            }
            let minimized = desktop::minimized_windows(app.pid);
            if restore_all && !minimized.is_empty() {
                desktop::set_minimized(&minimized, false);
                return Ok(());
            }
            // Without a window the usual click is useful: it restores or opens one.
            synth::post(&[Synth::Click { button: MouseButton::Left, at, mods: NONE }]);
            Ok(())
        }
        Act::Middle { bundle, force } => {
            let app = app(&bundle)?;
            let action = if force && bundle != FINDER { AppAction::ForceQuit } else { action };
            action.perform(&app)
        }
        Act::NewWindow(bundle) => new_window(&app(&bundle)?),
        Act::OpenFolder(path) => apps::open_paths(&[path], Some(FINDER)),
        Act::ShowStack(path) => {
            let tiles = map.context("The Dock is not tracked")?.tiles();
            let shown =
                tiles.items.iter().find(|item| matches!(&item.tile, Tile::Folder { path: other } if *other == path));
            shown.context("The folder left the Dock")?.press()
        }
        Act::Restore(bundle) => {
            let app = app(&bundle)?;
            if !desktop::open_windows(app.pid).is_empty() {
                return Ok(());
            }
            let minimized = desktop::minimized_windows(app.pid);
            // The Dock restores one after the release.
            std::thread::sleep(Duration::from_millis(400));
            if desktop::front_app().is_ok_and(|front| front.pid == app.pid) {
                desktop::set_minimized(&minimized, false);
            }
            Ok(())
        }
    }
}

fn new_window(app: &App) -> Result<()> {
    apps::activate(app.pid)?;
    let deadline = Instant::now() + Duration::from_millis(1500);
    while apps::frontmost().is_none_or(|front| front.pid != app.pid) {
        if Instant::now() >= deadline {
            return Err(anyhow!("{} did not come forward", app.name));
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    // The app takes over the menu bar a moment later.
    std::thread::sleep(Duration::from_millis(120));
    synth::post(&[Synth::KeyTap { key: keymap::letter('n'), mods: Mods { command: true, ..NONE } }]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: (f64, f64) = (500.0, 740.0);
    const ACTIVE: Kind = Kind::Active { restore_all: false };

    fn app(running: bool) -> Tile {
        Tile::App { bundle: "notes".into(), running }
    }

    fn left(kind: Kind, tile: &Tile, mods: Mods, front: &str) -> Decision {
        decide(kind, tile, MouseButton::Left, mods, AT, Some(front))
    }

    #[test]
    fn a_plain_click_counts_only_on_the_active_app() {
        assert_eq!(left(ACTIVE, &app(true), NONE, "notes"), Decision::Take(Act::Active("notes".into())));
        assert_eq!(left(ACTIVE, &app(true), NONE, "mail"), Decision::Pass);
        assert_eq!(left(ACTIVE, &app(true), OPTION, "notes"), Decision::Pass);
        assert_eq!(
            left(Kind::Active { restore_all: true }, &app(true), NONE, "mail"),
            Decision::Follow(Act::Restore("notes".into()))
        );
    }

    #[test]
    fn middle_click_forces_only_a_quit_and_only_with_option() {
        let middle = |quits, mods| decide(Kind::Middle { quits }, &app(true), MouseButton::Middle, mods, AT, None);
        let take = |force| Decision::Take(Act::Middle { bundle: "notes".into(), force });
        assert_eq!(middle(true, NONE), take(false));
        assert_eq!(middle(true, OPTION), take(true));
        assert_eq!(middle(false, OPTION), take(false));
        assert_eq!(
            decide(Kind::Middle { quits: true }, &app(false), MouseButton::Middle, NONE, AT, None),
            Decision::Pass
        );
    }

    #[test]
    fn shift_click_needs_a_running_app() {
        assert_eq!(left(Kind::Shift, &app(true), SHIFT, "mail"), Decision::Take(Act::NewWindow("notes".into())));
        assert_eq!(left(Kind::Shift, &app(false), SHIFT, "mail"), Decision::Pass);
    }

    #[test]
    fn folders_open_stack_and_menu_by_button() {
        let folder = Tile::Folder { path: "/Users/me/Downloads".into() };
        let click = |button, mods| decide(Kind::Folder, &folder, button, mods, AT, None);
        assert_eq!(click(MouseButton::Left, NONE), Decision::Take(Act::OpenFolder("/Users/me/Downloads".into())));
        assert_eq!(click(MouseButton::Right, NONE), Decision::Take(Act::ShowStack("/Users/me/Downloads".into())));
        assert_eq!(
            click(MouseButton::Right, OPTION),
            Decision::Replace(Synth::Click { button: MouseButton::Right, at: AT, mods: NONE })
        );
        assert_eq!(click(MouseButton::Left, Mods { command: true, ..NONE }), Decision::Pass);
        let smart = Tile::Folder { path: "/Users/me/Recent.savedSearch".into() };
        assert_eq!(left(Kind::Folder, &smart, NONE, "mail"), Decision::Pass);
        assert_eq!(left(Kind::Folder, &Tile::Other, NONE, "mail"), Decision::Pass);
    }
}
