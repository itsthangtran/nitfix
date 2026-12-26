//! Keeps Music closed, and sends the media keys to one chosen player.

use crate::options;
use anyhow::{Result, anyhow, bail};
use nitfix_core::{
    Feature, FeatureId, FilterSlot, Host, Input, InputFilter, Invocation, Output, Signal, Verdict,
    settings::{Control, OptionSpec},
};
use nitfix_platform::{
    apps,
    audio::{self, Direction},
    ax::Element,
    log,
    media_remote::{self, Command},
    process, result_panel,
};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc, LazyLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Sender},
    },
    time::{Duration, Instant},
};

const MUSIC: &str = "com.apple.Music";
const PODCASTS: &str = "com.apple.podcasts";
const SPOTIFY: &str = "com.spotify.client";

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

/// When this app itself started Music for a media key.
static OWN_LAUNCH: Stamp = Stamp(AtomicU64::new(0));

#[derive(Default)]
struct Recent {
    media_key: Stamp,
    /// The last key press or click, which can be the user opening Music.
    touch: Stamp,
    shift: AtomicBool,
}

struct Observer(Arc<Recent>);

impl InputFilter for Observer {
    fn on_input(&mut self, input: &Input, _: Option<&str>) -> Verdict {
        let recent = &self.0;
        let mods = match input {
            Input::MediaKey { code, down: true, mods, .. } => {
                if command(*code).is_some() {
                    recent.media_key.mark();
                }
                mods
            }
            Input::KeyDown(event) => {
                recent.touch.mark();
                &event.mods
            }
            Input::MouseDown { mods, .. } => {
                recent.touch.mark();
                mods
            }
            Input::ModsChanged { mods, .. } => mods,
            _ => return Verdict::Pass,
        };
        recent.shift.store(mods.shift, Ordering::Relaxed);
        Verdict::Pass
    }
}

/// What happened around the launch of Music.
#[derive(Clone, Copy, Debug, Default)]
struct Moment {
    media_key: Option<Duration>,
    touch: Option<Duration>,
    shift: bool,
    /// Headphones have media buttons that no event tap sees.
    bluetooth: bool,
    own_launch: Option<Duration>,
}

fn blocks(only_media_keys: bool, moment: Moment) -> bool {
    let within = |age: Option<Duration>, seconds| age.is_some_and(|age| age < Duration::from_secs(seconds));
    if within(moment.own_launch, 20) {
        return false;
    }
    if !only_media_keys {
        return !moment.shift;
    }
    let by_key = within(moment.media_key, 10) && moment.touch.is_none_or(|touch| moment.media_key < Some(touch));
    by_key || (moment.bluetooth && !within(moment.touch, 5))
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

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        if !matches!(signal, Signal::AppLaunched { bundle, .. } if bundle == MUSIC) {
            return Ok(());
        }
        let saved = host.options(self.id());
        let moment = Moment {
            media_key: self.recent.media_key.age(),
            touch: self.recent.touch.age(),
            shift: self.recent.shift.load(Ordering::Relaxed),
            bluetooth: audio::default_device(Direction::Output).is_some_and(|device| device.is_bluetooth()),
            own_launch: OWN_LAUNCH.age(),
        };
        if !blocks(options::flag(&saved, "only-media-keys", true), moment) {
            return Ok(());
        }
        let instead = options::app(&saved, "launch-instead").filter(|app| app != MUSIC);
        std::thread::Builder::new().name("nitfix-music".into()).spawn(move || {
            quit_music();
            if let Some(app) = instead
                && let Err(error) = apps::launch(&app, true)
            {
                log::error(format_args!("{app} did not open: {error:#}"));
            }
        })?;
        Ok(())
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![
            options::switch("only-media-keys", "Only when a media key opened it", true),
            options::spec("launch-instead", "Open another app instead", Control::App),
        ]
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

/// Keyboards send fast and rewind for the track keys.
fn command(code: u8) -> Option<Command> {
    match code {
        16 => Some(Command::PlayPause),
        17 | 19 => Some(Command::Next),
        18 | 20 => Some(Command::Previous),
        _ => None,
    }
}

const PLAYERS: [(&str, &str, &str); 3] =
    [("music", "Music", MUSIC), ("podcasts", "Podcasts", PODCASTS), ("spotify", "Spotify", SPOTIFY)];

fn installed() -> Vec<(&'static str, &'static str, &'static str)> {
    PLAYERS.into_iter().filter(|(_, _, bundle)| apps::locate(bundle).is_some()).collect()
}

fn target(saved: &Value) -> Result<(&'static str, &'static str)> {
    let wanted = options::text(saved, "target", "music");
    let players = installed();
    let player =
        players.iter().find(|(id, ..)| *id == wanted).ok_or_else(|| anyhow!("The chosen player is not installed"))?;
    Ok((player.0, player.2))
}

const PRESSED: &str = "pressed";

struct Keys(Box<dyn Fn(&'static str, Value) + Send + Sync>);

impl InputFilter for Keys {
    fn on_input(&mut self, input: &Input, _: Option<&str>) -> Verdict {
        let Input::MediaKey { code, down, repeat, .. } = input else { return Verdict::Pass };
        if command(*code).is_none() {
            return Verdict::Pass;
        }
        if *down && !repeat {
            (self.0)(PRESSED, json!(code));
        }
        Verdict::Consume
    }
}

/// Which player gets which command for a key. The target can change while the feature is on.
fn order(code: &Value, saved: &Value) -> Result<Option<(&'static str, Command)>> {
    let Some(command) = code.as_u64().and_then(|code| command(u8::try_from(code).ok()?)) else { return Ok(None) };
    Ok(Some((target(saved)?.1, command)))
}

#[derive(Default)]
pub struct MediaKeys {
    player: Option<Sender<(&'static str, Command)>>,
}

impl Feature for MediaKeys {
    fn id(&self) -> FeatureId {
        FeatureId::MediaKeysTarget
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        self.player = None;
        target(&host.options(self.id()))?;
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new().name("nitfix-player".into()).spawn(move || {
            for (bundle, command) in rx {
                if let Err(error) = control(bundle, command) {
                    log::error(format_args!("{bundle}: {error:#}"));
                    result_panel::show_message("exclamationmark.triangle", &format!("{error:#}"));
                }
            }
        })?;
        self.player = Some(tx);
        host.add_filter(self.id(), FilterSlot::Normal, Box::new(Keys(host.poster(self.id()))));
        Ok(())
    }

    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        self.player = None;
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        if let Signal::Custom { name: PRESSED, data } = signal
            && let Some(player) = &self.player
            && let Some(order) = order(data, &host.options(self.id()))?
        {
            player.send(order)?;
        }
        Ok(())
    }

    /// Reports the player, or changes it with `args.target`.
    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        let mut saved = host.options(self.id());
        if let Some(wanted) = invocation.args.get("target").and_then(Value::as_str).filter(|wanted| *wanted != "get") {
            if !saved.is_object() {
                saved = json!({});
            }
            saved["target"] = json!(wanted);
            target(&saved)?;
            host.set_options(self.id(), saved.clone());
        }
        Ok(Output { text: Some(target(&saved)?.0.to_owned()), ..Output::default() })
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        let choices: Vec<_> = installed().into_iter().map(|(id, name, _)| (id, name)).collect();
        vec![options::choice("target", "Player", "music", &choices)]
    }
}

fn control(bundle: &str, command: Command) -> Result<()> {
    let started = apps::find(bundle).is_empty();
    if started {
        if bundle == MUSIC {
            OWN_LAUNCH.mark();
        }
        let front = apps::frontmost();
        apps::launch(bundle, false)?;
        if let Some(front) = front {
            let player = bundle.to_owned();
            std::thread::Builder::new().name("nitfix-front".into()).spawn(move || keep_front(&front, &player))?;
        }
    }
    // A player that has just started refuses commands until its library is loaded.
    let deadline = Instant::now() + Duration::from_secs(if started { 12 } else { 1 });
    loop {
        let done = if bundle == PODCASTS { podcasts(command, started) } else { script(bundle, command) };
        let Err(error) = done else { return Ok(()) };
        let refused = error.downcast_ref() == Some(&process::ScriptError::NotAllowed);
        // Another try would open a player again that was just closed.
        if refused || apps::find(bundle).is_empty() || Instant::now() >= deadline {
            return Err(error);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Spotify comes to the front when it starts, even when opened in the background. Gives the front
/// back once, so a user who then goes to the player stays there.
fn keep_front(front: &apps::App, player: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        match apps::frontmost() {
            Some(now) if now.bundle == player => {
                if let Err(error) = apps::activate(front.pid) {
                    log::error(format_args!("{} did not come back to the front: {error:#}", front.bundle));
                }
                return;
            }
            // The user went somewhere else.
            Some(now) if now.pid != front.pid => return,
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

fn script(bundle: &str, command: Command) -> Result<()> {
    let verb = match command {
        Command::PlayPause => "playpause",
        Command::Next => "next track",
        // Goes to the start of the song first, as the key does.
        Command::Previous if bundle == MUSIC => "back track",
        Command::Previous => "previous track",
    };
    // The id is one of the constants above. AppleScript needs it here to know the verbs.
    process::osascript(&format!("tell application id \"{bundle}\" to {verb}"), &[], Duration::from_secs(60))?;
    Ok(())
}

/// Podcasts has no scripting, so it gets the command of a headphone button, or its menu item.
/// macOS brings it to the front when the command arrives while it starts, so then its menu
/// comes first.
fn podcasts(command: Command, started: bool) -> Result<()> {
    if started {
        let play = play_item()?.ok_or_else(|| anyhow!("Podcasts is still starting"))?;
        if command == Command::PlayPause {
            return Ok(play.perform("AXPress")?);
        }
    }
    let sent = media_remote::send(command, PODCASTS);
    if sent.is_ok() || command != Command::PlayPause {
        return sent;
    }
    match play_item()? {
        Some(item) => Ok(item.perform("AXPress")?),
        None => sent,
    }
}

fn play_item() -> Result<Option<Element>> {
    let Some(app) = apps::find(PODCASTS).into_iter().next() else { bail!("Podcasts is not running") };
    let bar = Element::app(app.pid).element("AXMenuBar")?;
    let children = |element: &Element| element.elements("AXChildren").unwrap_or_default();
    // Play and Pause share the Space key in every language.
    Ok(children(&bar)
        .iter()
        .flat_map(&children)
        .flat_map(|menu| children(&menu))
        .find(|item| item.string("AXMenuItemCmdChar").is_ok_and(|key| key == " ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn ago(seconds: u64) -> Option<Duration> {
        Some(Duration::from_secs(seconds))
    }

    #[test]
    fn music_is_blocked_only_when_a_media_key_opened_it() {
        assert!(blocks(true, Moment { media_key: ago(2), ..Moment::default() }));
        assert!(blocks(true, Moment { media_key: ago(2), touch: ago(30), ..Moment::default() }));
        assert!(!blocks(true, Moment { media_key: ago(60), ..Moment::default() }));
        assert!(!blocks(true, Moment::default()));
        // Play was pressed, then the user opened Music with a click.
        assert!(!blocks(true, Moment { media_key: ago(8), touch: ago(1), ..Moment::default() }));
    }

    #[test]
    fn headphone_buttons_count_when_nothing_was_pressed() {
        assert!(blocks(true, Moment { bluetooth: true, touch: ago(20), ..Moment::default() }));
        assert!(!blocks(true, Moment { bluetooth: true, touch: ago(1), ..Moment::default() }));
    }

    #[test]
    fn always_mode_lets_shift_and_our_own_launch_through() {
        assert!(blocks(false, Moment { touch: ago(1), ..Moment::default() }));
        assert!(!blocks(false, Moment { shift: true, ..Moment::default() }));
        assert!(!blocks(false, Moment { own_launch: ago(3), ..Moment::default() }));
        assert!(!blocks(true, Moment { own_launch: ago(3), media_key: ago(3), ..Moment::default() }));
    }

    #[test]
    fn a_key_goes_to_the_player_chosen_last() -> Result<()> {
        assert_eq!(order(&json!(16), &json!({}))?, Some((MUSIC, Command::PlayPause)));
        assert_eq!(order(&json!(17), &json!({ "target": "podcasts" }))?, Some((PODCASTS, Command::Next)));
        assert_eq!(order(&json!(0), &json!({ "target": "podcasts" }))?, None);
        Ok(())
    }

    #[test]
    fn media_keys_are_taken_once_per_press_and_volume_keys_pass() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let log = sent.clone();
        let mut keys = Keys(Box::new(move |_, code| log.lock().expect("lock").push(code)));
        let mut press =
            |code, down, repeat| keys.on_input(&Input::MediaKey { code, down, repeat, mods: Default::default() }, None);
        for (down, repeat) in [(true, false), (true, true), (false, false)] {
            assert_eq!(press(16, down, repeat), Verdict::Consume);
        }
        assert_eq!(press(0, true, false), Verdict::Pass);
        assert_eq!(*sent.lock().expect("lock"), [json!(16)]);
    }
}
