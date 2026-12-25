//! Opens Spotlight on one of its tabs. macOS has no direct way in, so this presses the Spotlight
//! shortcut and then the shortcut of the tab.

use crate::{elements, util};
use anyhow::{Result, bail};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Key, Mods, Output, Synth};
use nitfix_platform::{apps, symbolic_hotkeys, synth, windows};
use std::{sync::Mutex, time::Duration};

/// Spotlight lives in the first one when Siri AI is available.
const HOSTS: [&str; 2] = ["com.apple.campo", "com.apple.Spotlight"];
const LAYER: i32 = 23;
/// Opening this app shows Spotlight, also when its shortcut is off.
const LAUNCHER: &str = "com.apple.apps.launcher";
const OPEN_TIME: Duration = Duration::from_secs(3);

/// The tab this app opened last. Holding the lock also keeps two openings apart.
static SHOWN: Mutex<Option<Tab>> = Mutex::new(None);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tab {
    Apps,
    Files,
    Actions,
    Clipboard,
}

impl Tab {
    fn key(self) -> Key {
        Key(match self {
            Self::Apps => 18,
            Self::Files => 19,
            Self::Actions => 20,
            Self::Clipboard => 21,
        })
    }
}

fn is_open() -> bool {
    let hosts: Vec<i32> = HOSTS.iter().flat_map(|host| apps::find(host)).map(|app| app.pid).collect();
    windows::on_screen()
        .iter()
        .any(|window| window.layer == LAYER && window.bounds.width > 300.0 && hosts.contains(&window.pid))
}

/// The search field takes keys only once it exists.
fn has_field() -> bool {
    HOSTS.iter().filter_map(|host| elements::app(host)).any(|(_, app)| {
        let is_field = |element: &_| elements::has(element, "AXIdentifier", "SpotlightSearchField");
        app.windows().unwrap_or_default().iter().any(|window| elements::search(window, 5, &is_field).is_some())
    })
}

/// Opens Spotlight, or closes it when it is open.
fn toggle() -> Result<()> {
    match symbolic_hotkeys::get(symbolic_hotkeys::SPOTLIGHT)? {
        Some(hotkey) => {
            synth::post(&[Synth::KeyTap { key: hotkey.key, mods: hotkey.mods }]);
            Ok(())
        }
        None => apps::launch(LAUNCHER, true),
    }
}

fn show(tab: Tab) -> Result<()> {
    let Ok(mut shown) = SHOWN.try_lock() else { return Ok(()) };
    if is_open() {
        if shown.take() == Some(tab) {
            return toggle();
        }
    } else {
        toggle()?;
        if elements::wait(OPEN_TIME, || is_open().then_some(())).is_none() {
            bail!("Spotlight did not open");
        }
        elements::wait(Duration::from_secs(1), || has_field().then_some(()));
        std::thread::sleep(Duration::from_millis(100));
    }
    synth::post(&[Synth::KeyTap { key: tab.key(), mods: Mods { command: true, ..Mods::default() } }]);
    *shown = Some(tab);
    Ok(())
}

impl Feature for Tab {
    fn id(&self) -> FeatureId {
        match self {
            Self::Apps => FeatureId::SpotlightApps,
            Self::Files => FeatureId::SpotlightFiles,
            Self::Actions => FeatureId::SpotlightActions,
            Self::Clipboard => FeatureId::SpotlightClipboard,
        }
    }

    fn run(&mut self, _: &Invocation, _: &dyn Host) -> Result<Output> {
        let tab = *self;
        util::background("spotlight", move || show(tab))?;
        Ok(Output::default())
    }
}
