//! Keeps a media key from opening Music.

use anyhow::Result;
use nitfix_core::{Feature, FeatureId, FilterSlot, Host, Input, InputFilter, Signal, Verdict};
use nitfix_platform::{
    apps,
    audio::{self, Direction},
    log,
};
use std::{
    sync::{
        Arc, LazyLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

const MUSIC: &str = "com.apple.Music";

/// Milliseconds on a clock that starts with the app. Zero means never.
#[derive(Default)]
struct Stamp(AtomicU64);

impl Stamp {
    fn now() -> u64 {
        static START: LazyLock<Instant> = LazyLock::new(Instant::now);
        START.elapsed().as_millis() as u64 + 1
    }

    fn mark(&self) {
        self.0.store(Self::now(), Ordering::Relaxed);
    }

    fn age(&self) -> Option<Duration> {
        let at = self.0.load(Ordering::Relaxed);
        (at != 0).then(|| Duration::from_millis(Self::now().saturating_sub(at)))
    }
}

#[derive(Default)]
struct Recent {
    media_key: Stamp,
    /// The last key press or click, which can be the user opening Music.
    touch: Stamp,
}

struct Observer(Arc<Recent>);

impl InputFilter for Observer {
    fn on_input(&mut self, input: &Input, _: Option<&str>) -> Verdict {
        match input {
            // Play, next and previous. Keyboards send fast and rewind for the track keys.
            Input::MediaKey { code: 16..=20, down: true, .. } => self.0.media_key.mark(),
            Input::KeyDown(_) | Input::MouseDown { .. } => self.0.touch.mark(),
            _ => {}
        }
        Verdict::Pass
    }
}

/// Whether a media key opened Music just now. `bluetooth` headphones have media buttons that no
/// event tap sees.
fn by_media_key(media_key: Option<Duration>, touch: Option<Duration>, bluetooth: bool) -> bool {
    let within = |age: Option<Duration>, seconds| age.is_some_and(|age| age < Duration::from_secs(seconds));
    let pressed = within(media_key, 10) && touch.is_none_or(|touch| media_key < Some(touch));
    pressed || (bluetooth && !within(touch, 5))
}

#[derive(Default)]
pub struct BlockMusic {
    recent: Arc<Recent>,
}

impl Feature for BlockMusic {
    fn id(&self) -> FeatureId {
        FeatureId::BlockMusicLaunch
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        host.add_filter(self.id(), FilterSlot::Normal, Box::new(Observer(self.recent.clone())));
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, _: &dyn Host) -> Result<()> {
        if !matches!(signal, Signal::AppLaunched { bundle, .. } if bundle == MUSIC) {
            return Ok(());
        }
        let bluetooth = audio::default_device(Direction::Output).is_some_and(|device| device.is_bluetooth());
        if by_media_key(self.recent.media_key.age(), self.recent.touch.age(), bluetooth) {
            std::thread::Builder::new().name("nitfix-music".into()).spawn(quit_music)?;
        }
        Ok(())
    }
}

/// An app that is still starting can miss the first request.
fn quit_music() {
    for _ in 0..25 {
        let running = apps::find(MUSIC);
        if running.is_empty() {
            return;
        }
        for app in running {
            // It may have quit between the two calls.
            let _ = apps::terminate(app.pid, true);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    log::error("Music did not quit");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ago(seconds: u64) -> Option<Duration> {
        Some(Duration::from_secs(seconds))
    }

    #[test]
    fn music_is_blocked_only_when_a_media_key_opened_it() {
        assert!(by_media_key(ago(2), None, false));
        assert!(by_media_key(ago(2), ago(30), false));
        assert!(!by_media_key(ago(60), None, false));
        assert!(!by_media_key(None, None, false));
        // Play was pressed, then the user opened Music with a click.
        assert!(!by_media_key(ago(8), ago(1), false));
    }

    #[test]
    fn headphone_buttons_count_when_nothing_was_pressed() {
        assert!(by_media_key(None, ago(20), true));
        assert!(!by_media_key(None, ago(1), true));
    }
}
