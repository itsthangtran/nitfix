//! Mutes videos that Finder previews with Space.

use crate::shots::preview::collect;
use anyhow::Result;
use nitfix_core::{Feature, FeatureId, Host};
use nitfix_platform::{
    apps,
    audio::{self, AudioProcess, SilentTap},
    ax::Element,
    log, process,
};
use std::{
    collections::HashSet,
    sync::mpsc::{self, RecvTimeoutError, Sender},
    time::{Duration, Instant},
};

const FINDER: &str = "com.apple.finder";
/// Plays the sound of every Quick Look preview, also those of other apps.
const PLAYER: &str = "com.apple.quicklook.QuickLookUIService";
const LABELS: &str = "/System/Library/Frameworks/AVKit.framework/Versions/A/Resources/Localizable.loctable";
const IDLE: Duration = Duration::from_secs(2);
const BUSY: Duration = Duration::from_millis(150);
const PLAYING: Duration = Duration::from_millis(500);
/// How long to look for the mute button before the sound is cut another way.
const PATIENCE: Duration = Duration::from_millis(1500);
const DEPTH: u8 = 14;
const ELEMENTS: usize = 600;

enum News {
    Changed,
    Stop,
}

#[derive(Default)]
pub struct MutePreviews {
    worker: Option<Sender<News>>,
}

impl MutePreviews {
    fn stop(&mut self) {
        if let Some(worker) = self.worker.take() {
            let _ = worker.send(News::Stop);
        }
    }
}

impl Feature for MutePreviews {
    fn id(&self) -> FeatureId {
        FeatureId::QuicklookMute
    }

    fn enable(&mut self, _: &dyn Host) -> Result<()> {
        self.stop();
        let (tx, rx) = mpsc::channel();
        let changes = tx.clone();
        std::thread::Builder::new().name("nitfix-quicklook".into()).spawn(move || {
            let watch = audio::watch_playing(PLAYER, move || {
                let _ = changes.send(News::Changed);
            });
            // Without the watch the regular look below still finds previews, only later.
            let _watch = watch.inspect_err(|error| log::error(format_args!("Quick Look: {error:#}"))).ok();
            let (mut muting, labels) = (Muting::default(), labels());
            let mut taps = None;
            let mut pause = Duration::ZERO;
            while let Ok(News::Changed) | Err(RecvTimeoutError::Timeout) = rx.recv_timeout(pause) {
                pause = look(&mut muting, &labels, &mut taps);
            }
        })?;
        self.worker = Some(tx);
        Ok(())
    }

    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        self.stop();
        Ok(())
    }
}

/// One pass over the previews of Finder. Returns how long to wait for the next one.
fn look(muting: &mut Muting, labels: &HashSet<String>, tap: &mut Option<SilentTap>) -> Duration {
    let playing = finder_players();
    let button = if playing.is_empty() || tap.is_some() { None } else { mute_button(labels) };
    let title = button.as_ref().map(|(title, _)| title.as_str());
    match muting.step(!playing.is_empty(), title, Instant::now()) {
        Act::Press => {
            if let Some((_, button)) = button
                && let Err(error) = button.perform("AXPress")
            {
                log::error(format_args!("Quick Look mute button: {error}"));
                muting.failed();
            }
            BUSY
        }
        Act::Silence => {
            *tap = SilentTap::new(&playing).inspect_err(|error| log::error(format_args!("Quick Look: {error:#}"))).ok();
            PLAYING
        }
        Act::Wait => BUSY,
        Act::Rest if playing.is_empty() => {
            *tap = None;
            IDLE
        }
        Act::Rest => PLAYING,
    }
}

fn finder_players() -> Vec<AudioProcess> {
    let mut players = audio::processes();
    players.retain(|process| process.playing && process.bundle == PLAYER);
    if !players.is_empty() {
        let finder: Vec<_> = apps::find(FINDER).into_iter().map(|app| app.pid).collect();
        players.retain(|process| audio::responsible_pid(process.pid).is_some_and(|pid| finder.contains(&pid)));
    }
    players
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Press,
    Silence,
    Wait,
    Rest,
}

/// Mutes each preview once, so the user can turn its sound on again.
#[derive(Default)]
struct Muting {
    since: Option<Instant>,
    /// Title of the preview that was muted last.
    done: Option<String>,
    silenced: bool,
}

impl Muting {
    /// `button` is the title of the window with a mute button for sound that is on.
    fn step(&mut self, playing: bool, button: Option<&str>, now: Instant) -> Act {
        if !playing {
            *self = Self::default();
            return Act::Rest;
        }
        let since = *self.since.get_or_insert(now);
        if self.silenced {
            return Act::Rest;
        }
        match button {
            Some(title) if self.done.as_deref() == Some(title) => Act::Rest,
            Some(title) => {
                self.done = Some(title.to_owned());
                Act::Press
            }
            None if self.done.is_some() => Act::Rest,
            None if now.duration_since(since) < PATIENCE => Act::Wait,
            None => {
                self.silenced = true;
                Act::Silence
            }
        }
    }

    fn failed(&mut self) {
        self.done = None;
    }
}

/// The mute button in a Finder window or its Quick Look panel, with the title of that window.
fn mute_button(labels: &HashSet<String>) -> Option<(String, Element)> {
    let finder = apps::find(FINDER).into_iter().next()?;
    let mut left = ELEMENTS;
    let finder = Element::app(finder.pid);
    let mut windows = finder.windows().unwrap_or_default();
    windows.extend(finder.focused_window().ok().filter(|window| !windows.contains(window)));
    windows.into_iter().find_map(|window| {
        let title = window.string("AXTitle").unwrap_or_default();
        // File lists are long and never hold a player.
        let mut open = vec![(window, 0)];
        while let Some((element, depth)) = open.pop() {
            if left == 0 {
                return None;
            }
            left -= 1;
            let role = element.string("AXRole").unwrap_or_default();
            if ["AXOutline", "AXBrowser", "AXList", "AXTable", "AXToolbar"].contains(&role.as_str()) {
                continue;
            }
            if role == "AXButton" || role == "AXCheckBox" {
                let named = |name| element.string(name).is_ok_and(|text| labels.contains(&text.to_lowercase()));
                if ["AXDescription", "AXTitle", "AXHelp"].into_iter().any(named) {
                    return Some((title, element));
                }
            } else if depth < DEPTH {
                open.extend(
                    element.elements("AXChildren").unwrap_or_default().into_iter().map(|child| (child, depth + 1)),
                );
            }
        }
        None
    })
}

fn labels() -> HashSet<String> {
    let table = process::run("/usr/bin/plutil", &["-convert", "json", "-o", "-", LABELS], Duration::from_secs(10))
        .and_then(|text| Ok(serde_json::from_str(&text)?))
        .inspect_err(|error| log::error(format_args!("Quick Look labels: {error:#}")))
        .unwrap_or_default();
    collect(&table, &["mute", "mute/unmute"]).into_iter().chain(["mute".to_owned()]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_preview_is_muted_once() {
        let (mut muting, now) = (Muting::default(), Instant::now());
        assert_eq!(muting.step(true, None, now), Act::Wait);
        assert_eq!(muting.step(true, Some("a.mov"), now), Act::Press);
        assert_eq!(muting.step(true, None, now + PATIENCE), Act::Rest);
        // The user turned the sound on again.
        assert_eq!(muting.step(true, Some("a.mov"), now + PATIENCE), Act::Rest);
        assert_eq!(muting.step(true, Some("b.mov"), now + PATIENCE), Act::Press);
        assert_eq!(muting.step(false, None, now), Act::Rest);
        assert_eq!(muting.step(true, Some("b.mov"), now), Act::Press);
    }

    #[test]
    fn a_player_without_a_button_is_silenced_once() {
        let (mut muting, now) = (Muting::default(), Instant::now());
        assert_eq!(muting.step(true, None, now), Act::Wait);
        assert_eq!(muting.step(true, None, now + PATIENCE), Act::Silence);
        assert_eq!(muting.step(true, None, now + 2 * PATIENCE), Act::Rest);
    }
}
