//! Shortcuts that bring an app forward and, pressed again, put it away.

use crate::{
    common::{Options, Want, app, app_id, background, hotkey, state},
    desktop,
};
use anyhow::{Context, Result, bail};
use nitfix_core::{
    Feature, FeatureId, Host, Invocation, Key, Mods, Output, Signal,
    settings::{Hotkey, OptionSpec},
};
use nitfix_platform::{apps, hotkeys, process};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

const TERMINAL: &str = "com.apple.Terminal";
const MIN_ROWS: usize = 5;

/// The app to go back to, by the app that took its place.
type Previous = Arc<Mutex<Vec<(String, i32)>>>;

fn is_front(bundle: &str) -> bool {
    desktop::front_app().is_ok_and(|front| front.bundle == bundle)
}

fn show(bundle: &str, previous: &Previous) -> Result<()> {
    if let Ok(front) = desktop::front_app()
        && front.bundle != bundle
        && let Ok(mut previous) = previous.lock()
    {
        previous.retain(|(app, _)| app != bundle);
        previous.push((bundle.to_owned(), front.pid));
    }
    // Opening a running app also makes it show a window when it has none.
    apps::launch(bundle, true)
}

fn put_away(bundle: &str, previous: &Previous) -> Result<()> {
    for app in apps::find(bundle) {
        desktop::hide(app.pid)?;
    }
    let back =
        previous.lock().ok().and_then(|previous| previous.iter().find(|(app, _)| app == bundle).map(|(_, pid)| *pid));
    if let Some(pid) = back
        && apps::running().iter().any(|app| app.pid == pid && !app.hidden)
    {
        apps::activate(pid)?;
    }
    Ok(())
}

fn set(bundle: &str, on: bool, previous: &Previous) -> Result<()> {
    if on { show(bundle, previous) } else { put_away(bundle, previous) }
}

/// Reads a saved shortcut. Modifiers that are off may be missing.
fn parse_hotkey(value: &Value) -> Option<Hotkey> {
    let held = |name: &str| value.get("mods").and_then(|mods| mods.get(name)).and_then(Value::as_bool).unwrap_or(false);
    let mods = Mods {
        command: held("command"),
        shift: held("shift"),
        option: held("option"),
        control: held("control"),
        function: held("function"),
    };
    Some(Hotkey { key: Key(u16::try_from(value.get("key")?.as_u64()?).ok()?), mods })
}

#[derive(Default)]
pub struct AppHotkeys {
    previous: Previous,
    active: Vec<hotkeys::Registration>,
    rows: usize,
}

impl AppHotkeys {
    const ID: FeatureId = FeatureId::AppLaunchHotkeys;
}

impl Feature for AppHotkeys {
    fn id(&self) -> FeatureId {
        Self::ID
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        let options = Options::load(host, Self::ID);
        self.active.clear();
        self.rows = options.rows("app-");
        let mut refused = Vec::new();
        for row in 1..=self.rows {
            let (Some(bundle), Some(keys)) =
                (options.app(&format!("app-{row}")), parse_hotkey(options.get(&format!("shortcut-{row}"))))
            else {
                continue;
            };
            let (post, target) = (host.poster(Self::ID), bundle.clone());
            match hotkeys::register(keys, move || post("toggle", json!(target))) {
                Ok(active) => self.active.push(active),
                Err(error) => refused.push(format!("{bundle}: {error:#}")),
            }
        }
        if !refused.is_empty() {
            bail!(refused.join(". "));
        }
        Ok(())
    }

    fn disable(&mut self, _host: &dyn Host) -> Result<()> {
        self.active.clear();
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, _host: &dyn Host) -> Result<()> {
        if let Signal::Custom { name: "toggle", data: Value::String(bundle) } = signal {
            let (bundle, previous) = (bundle.clone(), self.previous.clone());
            background(Self::ID, move || set(&bundle, !is_front(&bundle), &previous));
        }
        Ok(())
    }

    /// Toggles `args.app`, or the app in the first row.
    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        let bundle = invocation.args.get("app").and_then(app_id).or_else(|| Options::load(host, Self::ID).app("app-1"));
        let bundle = bundle.context("Choose an app first")?;
        start(Self::ID, bundle, Want::read(invocation)?, self.previous.clone())
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        (1..=(self.rows + 1).max(MIN_ROWS))
            .flat_map(|row| {
                [app(&format!("app-{row}"), &format!("App {row}")), hotkey(&format!("shortcut-{row}"), "Shortcut")]
            })
            .collect()
    }
}

fn start(id: FeatureId, bundle: String, want: Want, previous: Previous) -> Result<Output> {
    let now = is_front(&bundle);
    let on = want.apply(now);
    if want != Want::Get {
        background(id, move || {
            set(&bundle, on, &previous)?;
            if on && bundle == TERMINAL { ensure_terminal_window() } else { Ok(()) }
        });
    }
    Ok(state(on))
}

/// Terminal can start without a window when it is set to restore none.
fn ensure_terminal_window() -> Result<()> {
    const WAITS: u32 = 10;
    for _ in 0..WAITS {
        std::thread::sleep(Duration::from_millis(200));
        let Some(terminal) = apps::find(TERMINAL).into_iter().next() else { continue };
        if !desktop::real_windows(terminal.pid).is_empty() {
            return Ok(());
        }
    }
    process::osascript(r#"tell application "Terminal" to do script """#, &[], Duration::from_secs(10))?;
    Ok(())
}

#[derive(Default)]
pub struct ToggleTerminal {
    previous: Previous,
}

impl Feature for ToggleTerminal {
    fn id(&self) -> FeatureId {
        FeatureId::ToggleTerminal
    }

    fn run(&mut self, invocation: &Invocation, _host: &dyn Host) -> Result<Output> {
        start(self.id(), TERMINAL.into(), Want::read(invocation)?, self.previous.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_load_with_and_without_every_modifier() {
        let mods = Mods { command: true, option: true, ..Mods::default() };
        let full = json!(Hotkey { key: Key(17), mods });
        assert_eq!(parse_hotkey(&full), Some(Hotkey { key: Key(17), mods }));
        assert_eq!(
            parse_hotkey(&json!({"key": 17, "mods": {"command": true, "option": true}})),
            Some(Hotkey { key: Key(17), mods })
        );
        assert_eq!(parse_hotkey(&Value::Null), None);
        assert_eq!(parse_hotkey(&json!({"key": 70000})), None);
    }
}
