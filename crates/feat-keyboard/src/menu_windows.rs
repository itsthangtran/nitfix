//! Opens and closes the windows of the Passwords, Weather and Now Playing menu bar items.

use crate::{
    elements::{self, MENU_BAR_AGENT},
    util::{self, Request},
};
use anyhow::{Result, bail};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output};
use nitfix_platform::apps;
use std::time::Duration;

/// The first is the item with artwork that appears while something plays.
const NOW_PLAYING: [&str; 2] = ["live-activity-pill-com.apple.MediaRemoteUIService", "com.apple.menuextra.now-playing"];

#[derive(Clone, Copy)]
pub enum MenuWindow {
    Passwords,
    Weather,
    NowPlaying,
}

impl Feature for MenuWindow {
    fn id(&self) -> FeatureId {
        match self {
            Self::Passwords => FeatureId::TogglePasswordsWindow,
            Self::Weather => FeatureId::ToggleWeatherWindow,
            Self::NowPlaying => FeatureId::ToggleNowPlayingWindow,
        }
    }

    fn run(&mut self, invocation: &Invocation, _: &dyn Host) -> Result<Output> {
        let (bundle, identifiers, missing): (_, &[&str], _) = match self {
            Self::Passwords => (
                "com.apple.Passwords.MenuBarExtra",
                &[],
                "Turn on “Show Passwords in Menu Bar” in the settings of the Passwords app first",
            ),
            Self::Weather => ("com.apple.weather.menu", &[], "Turn on Weather in System Settings > Menu Bar first"),
            Self::NowPlaying => {
                (MENU_BAR_AGENT, &NOW_PLAYING, "Now Playing is not in the menu bar. It appears while something plays")
            }
        };
        let Ok((pid, item)) = elements::menu_bar_item(bundle, identifiers) else { bail!(missing) };
        let open = elements::has_popover(pid, &item)?;
        match util::request(invocation, open)? {
            Request::Set(wanted) if wanted != open => {
                util::background("menu-window", move || {
                    apps::wait_for_shortcuts_question(Duration::from_secs(5));
                    // The end of the question may have closed the window already.
                    if elements::has_popover(pid, &item)? == wanted { Ok(()) } else { elements::press(&item) }
                })?;
                Ok(util::on_off(wanted))
            }
            _ => Ok(util::on_off(open)),
        }
    }
}
