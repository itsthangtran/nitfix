//! Notifications mirrored from an iPhone. macOS keeps this switch behind an Apple-only
//! entitlement, so it is flipped in System Settings through accessibility.

use crate::{
    panes::{self, control, poll, settings_pid},
    support::{Want, background, failure, on_off},
};
use anyhow::{Context, Result, anyhow, bail};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output, Permission, Signal};
use nitfix_platform::{apps, ax::Element, permissions, system_panes::Control};
use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread::sleep,
    time::Duration,
};

const PANE: &str = "x-apple.systempreferences:com.apple.Notifications-Settings.extension?RemoteNotifications";
const TEXT: &str =
    "/System/Library/ExtensionKit/Extensions/NotificationsSettings.appex/Contents/Resources/Localizable.loctable";
const LABEL: &str = "Allow notifications from iPhone";

/// What the switch in System Settings said, for as long as nobody else can have changed it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Known {
    /// Without the signals of an enabled feature a change would go unnoticed.
    watching: bool,
    on: Option<bool>,
}

impl Known {
    /// The switch was read. The user can change it as long as System Settings stays open.
    fn read(&mut self, on: bool, settings_open: bool) {
        self.on = (self.watching && !settings_open).then_some(on);
    }

    /// The state after carrying out `want`, or `None` when only macOS knows.
    fn after(self, want: Want) -> Option<bool> {
        match want {
            Want::Get => self.on,
            Want::Set(on) => Some(on),
            Want::Toggle => self.on.map(|on| !on),
        }
    }
}

#[derive(Default)]
pub struct IphoneNotifications {
    known: Arc<Mutex<Known>>,
}

fn lock(known: &Mutex<Known>) -> MutexGuard<'_, Known> {
    known.lock().unwrap_or_else(PoisonError::into_inner)
}

fn is_on(switch: &Element) -> Result<bool> {
    switch
        .number("AXValue")
        .map(|value| value != 0.0)
        .or_else(|_| switch.flag("AXValue"))
        .map_err(|error| anyhow!("The iPhone notifications switch cannot be read: {error}"))
}

/// Leaves System Settings and the app in front the way they were.
fn flip(want: Want, known: &Mutex<Known>) -> Result<()> {
    let front = apps::frontmost();
    let was_running = settings_pid().is_some();
    let result = find_switch().and_then(|switch| {
        let now = is_on(&switch)?;
        Ok(match want.target(now) {
            None => now,
            Some(on) => {
                switch.perform("AXPress").map_err(|error| anyhow!("{error}"))?;
                sleep(Duration::from_millis(500));
                if is_on(&switch)? != on {
                    bail!("System Settings did not change iPhone notifications");
                }
                on
            }
        })
    });
    if !was_running && let Some(pid) = settings_pid() {
        apps::terminate(pid, false)?;
    }
    if let Ok(on) = result {
        lock(known).read(on, was_running);
    }
    if let Some(front) = front.filter(|app| app.bundle != panes::SETTINGS) {
        apps::activate(front.pid)?;
    }
    result.map(drop)
}

fn find_switch() -> Result<Element> {
    apps::open_url(PANE)?;
    let titles = panes::labels(TEXT, LABEL);
    let mut opened = false;
    poll(|| {
        if let Some(switch) = control(Control::Switch, &titles) {
            return Ok(Some(switch));
        }
        // The link may stop at the list, where a row with the same name leads on.
        if !opened && let Some(row) = control(Control::Button, &titles) {
            opened = row.perform("AXPress").is_ok();
        }
        Ok(None)
    })?
    .context("This Mac has no setting for iPhone notifications")
}

impl Feature for IphoneNotifications {
    fn id(&self) -> FeatureId {
        FeatureId::IosNotificationsToggle
    }

    fn enable(&mut self, _: &dyn Host) -> Result<()> {
        *lock(&self.known) = Known { watching: true, on: None };
        Ok(())
    }

    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        *lock(&self.known) = Known::default();
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, _host: &dyn Host) -> Result<()> {
        if matches!(signal, Signal::AppLaunched { bundle, .. } if bundle == panes::SETTINGS) {
            lock(&self.known).on = None;
        }
        failure(signal)
    }

    /// Answers with the state it is about to set, because System Settings takes seconds. Says
    /// nothing when it does not know the state it starts from.
    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        let want = Want::from(invocation)?;
        let after = lock(&self.known).after(want);
        if want == Want::Get {
            return after.map(on_off).context("Only System Settings knows whether iPhone notifications are on");
        }
        if !permissions::check(Permission::Accessibility) {
            bail!("Changing iPhone notifications needs the Accessibility permission");
        }
        let known = self.known.clone();
        background(host, self.id(), move || flip(want, &known))?;
        Ok(after.map(on_off).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_that_was_never_read_is_not_guessed() {
        let known = Known { watching: true, on: None };
        assert_eq!(known.after(Want::Get), None);
        assert_eq!(known.after(Want::Toggle), None);
        assert_eq!(known.after(Want::Set(true)), Some(true));
    }

    #[test]
    fn a_read_state_counts_only_while_nobody_else_can_change_it() {
        let mut known = Known { watching: true, on: None };
        known.read(true, false);
        assert_eq!((known.after(Want::Get), known.after(Want::Toggle)), (Some(true), Some(false)));
        // System Settings was open already and stays open.
        known.read(true, true);
        assert_eq!(known.after(Want::Get), None);
        // A feature that is off hears nothing about later changes.
        let mut deaf = Known::default();
        deaf.read(true, false);
        assert_eq!(deaf.after(Want::Get), None);
    }
}
