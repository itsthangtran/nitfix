//! Clearing the clipboard, by hand and by itself, and stopping its sync with other devices.

use crate::state::{Setting, StateFile};
use anyhow::Result;
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output, Signal, settings::Settings};
use nitfix_platform::{
    defaults::{self, Domain},
    pasteboard, paths,
};
use serde_json::json;
use std::{fs, time::Duration};

const LIFETIME: Duration = Duration::from_secs(60);
const TIMER: u64 = 1;

pub struct Clear;

impl Feature for Clear {
    fn id(&self) -> FeatureId {
        FeatureId::ClearClipboard
    }

    fn run(&mut self, _: &Invocation, _: &dyn Host) -> Result<Output> {
        pasteboard::clear();
        Ok(Output::default())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    /// The clipboard changed, or is looked at for the first time.
    Copied {
        count: i64,
        empty: bool,
    },
    /// The timer fired while the clipboard was at `count`.
    Expired {
        count: i64,
    },
    /// The Mac sleeps or locks.
    Away,
    Cleared {
        count: i64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Effect {
    None,
    StartTimer,
    Clear,
}

/// The copy the timer runs for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Watched(Option<i64>);

fn step(state: Watched, event: Event) -> (Watched, Effect) {
    match event {
        Event::Copied { empty: true, .. } => (Watched(None), Effect::None),
        Event::Copied { count, .. } if state.0 == Some(count) => (state, Effect::None),
        Event::Copied { count, .. } => (Watched(Some(count)), Effect::StartTimer),
        Event::Expired { count } => match state.0 {
            None => (state, Effect::None),
            Some(watched) if watched == count => (state, Effect::Clear),
            // Something newer was copied and its own signal is still on the way.
            Some(_) => (Watched(Some(count)), Effect::StartTimer),
        },
        Event::Away => (state, Effect::Clear),
        Event::Cleared { .. } => (Watched(None), Effect::None),
    }
}

#[derive(Default)]
pub struct AutoClear {
    state: Watched,
}

impl AutoClear {
    fn apply(&mut self, event: Event, host: &dyn Host) {
        let (state, effect) = step(self.state, event);
        self.state = state;
        match effect {
            Effect::None => {}
            Effect::StartTimer => host.wake_after(self.id(), LIFETIME, TIMER),
            Effect::Clear => {
                pasteboard::clear();
                self.state = step(self.state, Event::Cleared { count: pasteboard::change_count() }).0;
            }
        }
    }
}

impl Feature for AutoClear {
    fn id(&self) -> FeatureId {
        FeatureId::AutoClearClipboard
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        self.state = Watched::default();
        self.apply(Event::Copied { count: pasteboard::change_count(), empty: pasteboard::types().is_empty() }, host);
        Ok(())
    }

    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        self.state = Watched::default();
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        match signal {
            Signal::PasteboardChanged { count } => {
                self.apply(Event::Copied { count: *count, empty: pasteboard::types().is_empty() }, host);
            }
            Signal::Timer { token: TIMER } => self.apply(Event::Expired { count: pasteboard::change_count() }, host),
            Signal::WillSleep | Signal::ScreenLocked => self.apply(Event::Away, host),
            _ => {}
        }
        Ok(())
    }
}

pub struct NoUniversalClipboard;

fn sharing() -> Setting {
    Setting {
        domain: Domain::app("com.apple.coreservices.useractivityd"),
        key: "ClipboardSharingEnabled",
        saved: StateFile::new("disable-universal-clipboard"),
    }
}

/// Puts the user's value back, unless the feature is only stopping because the app quits.
fn allow_again(sharing: &Setting, settings: &[u8]) -> Result<bool> {
    if still_on(settings, FeatureId::DisableUniversalClipboard) { Ok(false) } else { sharing.restore() }
}

/// Whether the switch is still on in the saved settings. The engine saves the switch before it
/// turns a feature off, so a feature that is still on is only stopping because the app quits.
fn still_on(settings: &[u8], id: FeatureId) -> bool {
    serde_json::from_slice::<serde_json::Value>(settings)
        .ok()
        .and_then(|value| {
            let entry = value.get("features")?.get(id.slug())?.clone();
            let settings: Settings = serde_json::from_value(json!({ "features": { id.slug(): entry } })).ok()?;
            Some(settings.features.get(&id)?.enabled)
        })
        .unwrap_or(false)
}

impl Feature for NoUniversalClipboard {
    fn id(&self) -> FeatureId {
        FeatureId::DisableUniversalClipboard
    }

    fn enable(&mut self, _: &dyn Host) -> Result<()> {
        if sharing().change(&json!(false))? {
            defaults::restart("useractivityd");
        }
        Ok(())
    }

    /// Unlike other features this one keeps working while the app is not open.
    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        let settings = fs::read(paths::support_dir().join("settings.json")).unwrap_or_default();
        if allow_again(&sharing(), &settings)? {
            defaults::restart("useractivityd");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copied(count: i64) -> Event {
        Event::Copied { count, empty: false }
    }

    #[test]
    fn a_copy_expires_unless_something_newer_was_copied() {
        let (state, effect) = step(Watched::default(), copied(5));
        assert_eq!(effect, Effect::StartTimer);
        assert_eq!(step(state, Event::Expired { count: 5 }).1, Effect::Clear);
        // The newer copy happened, but the clipboard is only polled twice a second.
        let (state, effect) = step(state, Event::Expired { count: 6 });
        assert_eq!(effect, Effect::StartTimer);
        // Its late signal must not shorten or restart the timer.
        assert_eq!(step(state, copied(6)), (state, Effect::None));
        assert_eq!(step(state, copied(7)), (Watched(Some(7)), Effect::StartTimer));
    }

    #[test]
    fn clearing_does_not_start_another_timer() {
        let state = step(Watched(Some(5)), Event::Cleared { count: 6 }).0;
        let (state, effect) = step(state, Event::Copied { count: 6, empty: true });
        assert_eq!(effect, Effect::None);
        assert_eq!(step(state, Event::Expired { count: 6 }).1, Effect::None);
    }

    #[test]
    fn sleep_and_lock_clear_at_once() {
        assert_eq!(step(Watched(None), Event::Away).1, Effect::Clear);
        assert_eq!(step(Watched(Some(1)), Event::Away).1, Effect::Clear);
    }

    #[test]
    fn turning_off_returns_the_users_own_value_even_after_a_relaunch() -> Result<()> {
        let dir = std::env::temp_dir().canonicalize()?.join(format!("nitfix-sharing-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let sharing = Setting {
            domain: Domain::app(dir.join("sample").to_string_lossy()),
            key: "ClipboardSharingEnabled",
            saved: StateFile::at(dir.join("state.json")),
        };
        let on = br#"{"features":{"disable-universal-clipboard":{"enabled":true}}}"#;
        for before in [Some(json!(false)), Some(json!(true)), None] {
            sharing.domain.write(sharing.key, before.as_ref())?;
            sharing.change(&json!(false))?;
            // The app quits and opens again with the feature on.
            assert!(!allow_again(&sharing, on)?);
            assert_eq!(sharing.domain.read(sharing.key)?, Some(json!(false)));
            sharing.change(&json!(false))?;
            allow_again(&sharing, b"")?;
            assert_eq!(sharing.domain.read(sharing.key)?, before);
        }
        fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn quitting_is_told_apart_from_turning_off() {
        let id = FeatureId::DisableUniversalClipboard;
        assert!(still_on(
            br#"{"features":{"disable-universal-clipboard":{"enabled":true},"unknown":{"enabled":1}}}"#,
            id
        ));
        assert!(!still_on(br#"{"features":{"disable-universal-clipboard":{"enabled":false}}}"#, id));
        assert!(!still_on(b"", id));
    }
}
