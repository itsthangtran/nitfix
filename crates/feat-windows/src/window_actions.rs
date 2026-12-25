//! One-shot actions on many windows, and the jump to another Space.

use crate::{common::background, desktop};
use anyhow::{Result, bail};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Key, Mods, Output, Synth};
use nitfix_platform::{
    apps::App,
    defaults::Domain,
    log, mission_control,
    spaces::{self, Direction, Display},
    synth, windows,
};
use serde_json::Value;
use std::time::{Duration, Instant};

type Work = fn() -> Result<()>;

pub struct WindowAction {
    id: FeatureId,
    work: Work,
}

pub fn features() -> Vec<Box<dyn Feature>> {
    let actions: [(FeatureId, Work); 11] = [
        (FeatureId::HideAllWindows, hide_all),
        (FeatureId::IsolateWindow, isolate),
        (FeatureId::MinimizeAllWindows, minimize_all),
        (FeatureId::MinimizeAllExceptFront, minimize_all_except_front),
        (FeatureId::MinimizeAppExceptFront, minimize_app_except_front),
        (FeatureId::UnminimizeAllWindows, unminimize_all),
        (FeatureId::UnminimizeAppWindows, unminimize_app),
        (FeatureId::UnminimizeAppFirstWindow, unminimize_app_first),
        (FeatureId::ShowDesktop, mission_control::toggle_desktop),
        (FeatureId::NextSpace, || switch_space(Direction::Next)),
        (FeatureId::PreviousSpace, || switch_space(Direction::Previous)),
    ];
    actions.into_iter().map(|(id, work)| Box::new(WindowAction { id, work }) as Box<dyn Feature>).collect()
}

impl Feature for WindowAction {
    fn id(&self) -> FeatureId {
        self.id
    }

    fn run(&mut self, _invocation: &Invocation, _host: &dyn Host) -> Result<Output> {
        background(self.id, self.work);
        Ok(Output::default())
    }
}

/// One app that refuses must not keep the others visible.
fn hide(app: &App) {
    if let Err(error) = desktop::hide(app.pid) {
        log::info(format_args!("{} stays visible: {error:#}", app.name));
    }
}

/// macOS keeps the active app visible when no other app can take over, so this app takes over first.
fn hide_all() -> Result<()> {
    const ROUNDS: usize = 5;
    for _ in 0..ROUNDS {
        let shown = shown_apps();
        if shown.is_empty() {
            return Ok(());
        }
        desktop::take_over();
        shown.iter().for_each(hide);
        std::thread::sleep(Duration::from_millis(200));
    }
    match shown_apps().first() {
        Some(app) => bail!("{} did not hide", app.name),
        None => Ok(()),
    }
}

/// Regular apps with a window on screen.
fn shown_apps() -> Vec<App> {
    let visible = windows::on_screen();
    let mut apps = desktop::regular_apps();
    apps.retain(|app| visible.iter().any(|window| window.pid == app.pid && window.layer == 0));
    apps
}

fn isolate() -> Result<()> {
    let front = desktop::front_app()?;
    let others: Vec<App> =
        desktop::regular_apps().into_iter().filter(|app| app.pid != front.pid && !app.hidden).collect();
    desktop::for_each(&others, hide);
    minimize_except_front(&front);
    Ok(())
}

fn minimize_except_front(app: &App) {
    let open = desktop::open_windows(app.pid);
    desktop::set_minimized(open.get(1..).unwrap_or_default(), true);
}

fn minimize_all() -> Result<()> {
    desktop::for_each(&desktop::regular_apps(), |app| desktop::set_minimized(&desktop::open_windows(app.pid), true));
    Ok(())
}

fn minimize_all_except_front() -> Result<()> {
    let front = desktop::front_app()?;
    desktop::for_each(&desktop::regular_apps(), |app| {
        if app.pid == front.pid {
            minimize_except_front(app);
        } else {
            desktop::set_minimized(&desktop::open_windows(app.pid), true);
        }
    });
    Ok(())
}

fn minimize_app_except_front() -> Result<()> {
    minimize_except_front(&desktop::front_app()?);
    Ok(())
}

fn unminimize_all() -> Result<()> {
    desktop::for_each(&desktop::regular_apps(), |app| {
        desktop::set_minimized(&desktop::minimized_windows(app.pid), false)
    });
    Ok(())
}

fn unminimize_app() -> Result<()> {
    desktop::set_minimized(&desktop::minimized_windows(desktop::front_app()?.pid), false);
    Ok(())
}

fn unminimize_app_first() -> Result<()> {
    let minimized = desktop::minimized_windows(desktop::front_app()?.pid);
    desktop::set_minimized(minimized.get(..1).unwrap_or_default(), false);
    Ok(())
}

fn has_neighbour(display: &Display, direction: Direction) -> bool {
    let end = if direction == Direction::Next { display.spaces.last() } else { display.spaces.first() };
    end.is_some_and(|end| *end != display.current)
}

fn switch_space(direction: Direction) -> Result<()> {
    const LIMIT: Duration = Duration::from_millis(600);
    let before = spaces::displays()?;
    if !has_neighbour(&spaces::active_display()?, direction) && before.len() == 1 {
        return Ok(());
    }
    let result = spaces::swipe(direction);
    if let Err(error) = &result {
        log::error(format_args!("the instant switch failed: {error:#}"));
    }
    let start = Instant::now();
    while result.is_ok() && start.elapsed() < LIMIT {
        std::thread::sleep(Duration::from_millis(30));
        if spaces::displays()?.iter().zip(&before).any(|(now, then)| now.current != then.current) {
            return Ok(());
        }
    }
    if !before.iter().any(|display| has_neighbour(display, direction)) {
        return Ok(());
    }
    let saved = Domain::app("com.apple.symbolichotkeys").read("AppleSymbolicHotKeys").ok().flatten();
    synth::post(&[system_shortcut(saved.as_ref(), direction)]);
    Ok(())
}

/// The shortcut set in System Settings, or Control with an arrow key.
fn system_shortcut(saved: Option<&Value>, direction: Direction) -> Synth {
    let (id, key) = if direction == Direction::Next { ("81", 124) } else { ("79", 123) };
    let custom = || {
        let numbers = saved?.get(id)?.get("value")?.get("parameters")?.as_array()?;
        let flags = numbers.get(2)?.as_u64()?;
        let held = |bit: u32| flags & (1 << bit) != 0;
        let mods = Mods { shift: held(17), control: held(18), option: held(19), command: held(20), function: false };
        Some(Synth::KeyTap { key: Key(u16::try_from(numbers.get(1)?.as_u64()?).ok()?), mods })
    };
    custom().unwrap_or(Synth::KeyTap { key: Key(key), mods: Mods { control: true, ..Mods::default() } })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn there_is_no_space_past_either_end() {
        let display = |current| Display { id: "A".into(), current, spaces: vec![1, 5, 9] };
        assert!(!has_neighbour(&display(1), Direction::Previous) && has_neighbour(&display(1), Direction::Next));
        assert!(!has_neighbour(&display(9), Direction::Next) && has_neighbour(&display(9), Direction::Previous));
    }

    #[test]
    fn a_changed_system_shortcut_is_used() {
        let control = Mods { control: true, ..Mods::default() };
        assert_eq!(system_shortcut(None, Direction::Next), Synth::KeyTap { key: Key(124), mods: control });
        let saved = json!({"79": {"enabled": true, "value": {"type": "standard", "parameters": [65535, 116, 1_310_720]}}, "81": {"enabled": true}});
        let mods = Mods { command: true, ..control };
        assert_eq!(system_shortcut(Some(&saved), Direction::Previous), Synth::KeyTap { key: Key(116), mods });
        assert_eq!(system_shortcut(Some(&saved), Direction::Next), Synth::KeyTap { key: Key(124), mods: control });
    }
}
