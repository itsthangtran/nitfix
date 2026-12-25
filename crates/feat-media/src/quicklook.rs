//! Mutes videos that Finder previews with Space.

use crate::shots::preview::collect;
use anyhow::Result;
use nitfix_core::{Feature, FeatureId, Host};
use nitfix_platform::{Rect, apps, audio, ax::Element, log, process, synth};
use std::{
    collections::HashSet,
    sync::mpsc::{self, RecvTimeoutError, Sender},
    time::{Duration, Instant},
};

const FINDER: &str = "com.apple.finder";
/// Plays the sound of every Quick Look preview, also those of other apps.
const PLAYER: &str = "com.apple.quicklook.QuickLookUIService";
/// Accessibility subrole of the Quick Look panel.
const PANEL: &str = "Quick Look";
/// Accessibility identifier of the movie inside it.
const MOVIE: &str = "Movie preview";
const LABELS: &str = "/System/Library/Frameworks/AVKit.framework/Versions/A/Resources/Localizable.loctable";
const IDLE: Duration = Duration::from_secs(2);
const BUSY: Duration = Duration::from_millis(100);
const PLAYING: Duration = Duration::from_millis(500);
/// How long the pointer may rest on a movie before the mute button must show.
const PATIENCE: Duration = Duration::from_secs(3);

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
            let mut visit = None;
            let mut pause = Duration::ZERO;
            while let Ok(News::Changed) | Err(RecvTimeoutError::Timeout) = rx.recv_timeout(pause) {
                pause = look(&mut muting, &labels, &mut visit);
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

/// The pointer while it rests on a preview for a moment.
struct Visit {
    home: (f64, f64),
    at: (f64, f64),
}

impl Visit {
    /// Whether the pointer is still where it was put, so the user did not move it.
    fn undisturbed(&self, (x, y): (f64, f64)) -> bool {
        (x - self.at.0).abs() < 2.0 && (y - self.at.1).abs() < 2.0
    }
}

/// One pass over the previews of Finder. Returns how long to wait for the next one.
fn look(muting: &mut Muting, labels: &HashSet<String>, visit: &mut Option<Visit>) -> Duration {
    let playing = finder_is_playing();
    let preview = if playing { preview(labels) } else { None };
    let seen = preview.as_ref().map(|preview| (preview.name.as_str(), preview.sound));
    let act = muting.step(playing, seen, Instant::now());
    match (act, preview) {
        (Act::Reveal, Some(preview)) => {
            let pointer = synth::pointer();
            let home = match visit {
                Some(visit) if !visit.undisturbed(pointer) => return BUSY,
                Some(visit) => visit.home,
                None => pointer,
            };
            let (x, y) = preview.frame.center();
            // Resting on the same point again would not count as a move.
            let at = (x + f64::from(muting.moves % 2), y);
            synth::move_pointer(at);
            *visit = Some(Visit { home, at });
            return BUSY;
        }
        (Act::Press, Some(Preview { button: Some(button), .. })) => {
            if let Err(error) = button.perform("AXPress") {
                log::error(format_args!("Quick Look mute button: {error}"));
            }
        }
        (Act::GiveUp, _) => log::error("Quick Look showed no mute button"),
        _ => {}
    }
    if let Some(visit) = visit.take().filter(|visit| visit.undisturbed(synth::pointer())) {
        synth::move_pointer(visit.home);
    }
    if playing { PLAYING } else { IDLE }
}

fn finder_is_playing() -> bool {
    let mut players = audio::processes();
    players.retain(|process| process.playing && process.bundle == PLAYER);
    if players.is_empty() {
        return false;
    }
    let finder: Vec<_> = apps::find(FINDER).into_iter().map(|app| app.pid).collect();
    players.iter().any(|process| audio::responsible_pid(process.pid).is_some_and(|pid| finder.contains(&pid)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    /// Rest the pointer on the movie, because Quick Look only has a mute button then.
    Reveal,
    Press,
    GiveUp,
    Rest,
}

/// Mutes each preview once, so the user can turn its sound on again.
#[derive(Default)]
struct Muting {
    name: String,
    since: Option<Instant>,
    moves: u32,
    done: bool,
}

impl Muting {
    /// `seen` is the name of the previewed file and whether its sound is on, once that shows.
    fn step(&mut self, playing: bool, seen: Option<(&str, Option<bool>)>, now: Instant) -> Act {
        // A closed panel starts over, so the same file is muted again the next time.
        let Some((name, sound)) = seen.filter(|_| playing) else {
            *self = Self::default();
            return Act::Rest;
        };
        if self.name != name {
            *self = Self { name: name.to_owned(), ..Self::default() };
        }
        if self.done {
            return Act::Rest;
        }
        let since = *self.since.get_or_insert(now);
        self.done = true;
        match sound {
            Some(true) => Act::Press,
            Some(false) => Act::Rest,
            None if now.duration_since(since) < PATIENCE => {
                self.done = false;
                self.moves += 1;
                Act::Reveal
            }
            None => Act::GiveUp,
        }
    }
}

struct Preview {
    name: String,
    frame: Rect,
    button: Option<Element>,
    sound: Option<bool>,
}

/// The movie in the Quick Look panel of Finder.
fn preview(labels: &HashSet<String>) -> Option<Preview> {
    let finder = Element::app(apps::find(FINDER).into_iter().next()?.pid);
    let panel = finder
        .windows()
        .ok()?
        .into_iter()
        .find(|window| window.string("AXSubrole").is_ok_and(|subrole| subrole == PANEL))?;
    let children = |element: &Element| element.elements("AXChildren").unwrap_or_default();
    let top = children(&panel);
    let name = top.iter().find(|child| has_role(child, "AXStaticText"))?.string("AXValue").ok()?;
    // Sound files and pictures have no such view.
    let movie = top.iter().find(|child| child.string("AXIdentifier").is_ok_and(|id| id == MOVIE))?;
    let mut preview = Preview { name, frame: movie.frame().ok()?, button: None, sound: None };
    let named = |element: &Element| {
        ["AXDescription", "AXTitle", "AXHelp"]
            .into_iter()
            .any(|name| element.string(name).is_ok_and(|text| labels.contains(&text.to_lowercase())))
    };
    // The volume slider comes after its button.
    let controls = children(movie);
    if let Some(at) = controls.iter().position(|control| has_role(control, "AXButton") && named(control)) {
        let volume = controls[at..].iter().find(|control| has_role(control, "AXSlider"));
        preview.sound = Some(volume.and_then(|volume| volume.number("AXValue").ok()).is_none_or(|volume| volume > 0.0));
        preview.button = Some(controls[at].clone());
    }
    Some(preview)
}

fn has_role(element: &Element, role: &str) -> bool {
    element.string("AXRole").is_ok_and(|found| found == role)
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
        assert_eq!(muting.step(true, Some(("a.mov", None)), now), Act::Reveal);
        assert_eq!(muting.step(true, Some(("a.mov", Some(true))), now), Act::Press);
        // The user turned the sound on again.
        assert_eq!(muting.step(true, Some(("a.mov", Some(true))), now), Act::Rest);
        assert_eq!(muting.step(true, Some(("a.mov", None)), now + 2 * PATIENCE), Act::Rest);
        assert_eq!(muting.step(true, Some(("b.mov", None)), now + 2 * PATIENCE), Act::Reveal);
        assert_eq!(muting.step(false, None, now), Act::Rest);
        assert_eq!(muting.step(true, Some(("b.mov", Some(true))), now), Act::Press);
    }

    #[test]
    fn the_same_file_is_muted_again_after_its_panel_closed() {
        let (mut muting, now) = (Muting::default(), Instant::now());
        assert_eq!(muting.step(true, Some(("a.mov", Some(true))), now), Act::Press);
        // The player still runs for a moment without a panel.
        assert_eq!(muting.step(true, None, now), Act::Rest);
        assert_eq!(muting.step(true, Some(("a.mov", Some(true))), now), Act::Press);
    }

    #[test]
    fn a_silent_preview_is_not_toggled() {
        let (mut muting, now) = (Muting::default(), Instant::now());
        // Quick Look keeps the mute when the arrow keys go to the next movie.
        assert_eq!(muting.step(true, Some(("b.mov", Some(false))), now), Act::Rest);
        assert_eq!(muting.step(true, Some(("b.mov", Some(true))), now), Act::Rest);
    }

    #[test]
    fn the_pointer_is_not_held_forever() {
        let (mut muting, now) = (Muting::default(), Instant::now());
        assert_eq!(muting.step(true, None, now), Act::Rest);
        assert_eq!(muting.step(true, Some(("a.mov", None)), now), Act::Reveal);
        assert_eq!(muting.step(true, Some(("a.mov", None)), now + PATIENCE), Act::GiveUp);
        assert_eq!(muting.step(true, Some(("a.mov", None)), now + PATIENCE), Act::Rest);
    }
}
