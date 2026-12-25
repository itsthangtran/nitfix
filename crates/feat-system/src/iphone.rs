//! Notifications mirrored from an iPhone. macOS keeps this switch behind an Apple-only
//! entitlement, so it is flipped in System Settings through accessibility.

use crate::{
    panes::{self, control, poll, settings_pid},
    state,
    support::{Want, background, failure, on_off},
};
use anyhow::{Context, Result, anyhow, bail};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output, Permission, Signal};
use nitfix_platform::{apps, ax::Element, permissions, system_panes::Control};
use std::{thread::sleep, time::Duration};

const PANE: &str = "x-apple.systempreferences:com.apple.Notifications-Settings.extension?RemoteNotifications";
const TEXT: &str =
    "/System/Library/ExtensionKit/Extensions/NotificationsSettings.appex/Contents/Resources/Localizable.loctable";
const LABEL: &str = "Allow notifications from iPhone";

pub struct IphoneNotifications;

fn memory() -> state::File {
    state::File::new("ios-notifications-toggle")
}

fn is_on(switch: &Element) -> Result<bool> {
    switch
        .number("AXValue")
        .map(|value| value != 0.0)
        .or_else(|_| switch.flag("AXValue"))
        .map_err(|error| anyhow!("The iPhone notifications switch cannot be read: {error}"))
}

/// Leaves System Settings and the app in front the way they were.
fn flip(want: Want) -> Result<()> {
    let front = apps::frontmost();
    let was_running = settings_pid().is_some();
    let result = find_switch().and_then(|switch| {
        let now = is_on(&switch)?;
        let state = match want.target(now) {
            None => now,
            Some(on) => {
                switch.perform("AXPress").map_err(|error| anyhow!("{error}"))?;
                sleep(Duration::from_millis(500));
                if is_on(&switch)? != on {
                    bail!("System Settings did not change iPhone notifications");
                }
                on
            }
        };
        memory().save(&Some(state))
    });
    if !was_running && let Some(pid) = settings_pid() {
        apps::terminate(pid, false)?;
    }
    if let Some(front) = front.filter(|app| app.bundle != panes::SETTINGS) {
        apps::activate(front.pid)?;
    }
    result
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

    fn on_signal(&mut self, signal: &Signal, _host: &dyn Host) -> Result<()> {
        failure(signal)
    }

    /// Answers with the state it is about to set, because System Settings takes seconds.
    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        let want = Want::from(invocation)?;
        let known: Option<bool> = memory().load()?;
        if want == Want::Get {
            return known.map(on_off).context("The state is known after the first change made with Nitfix");
        }
        if !permissions::check(Permission::Accessibility) {
            bail!("Changing iPhone notifications needs the Accessibility permission");
        }
        background(host, self.id(), move || flip(want))?;
        // macOS starts with them on.
        let now = known.unwrap_or(true);
        Ok(on_off(if let Want::Set(on) = want { on } else { !now }))
    }
}
