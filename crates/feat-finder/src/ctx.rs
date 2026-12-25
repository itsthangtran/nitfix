//! What the Finder features share: the cached keyboard focus that input filters read, the
//! keyboard layout, and a few agreements between features.

use crate::view::{self, Focus};
use anyhow::{Result, bail};
use nitfix_core::{FeatureId, Input, Key, Mods, MouseButton, Signal, Synth};
use nitfix_platform::{apps, ax::Observer, finder_events, log, synth};
use std::{
    collections::{BTreeSet, HashMap},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};

pub const FINDER: &str = "com.apple.finder";
pub const COMMAND: Mods = Mods { command: true, shift: false, option: false, control: false, function: false };
/// Finder is still starting, so its observer could not be set up yet.
const RETRY: Duration = Duration::from_millis(500);
const SETTLE: Duration = Duration::from_millis(100);
/// Then the focus stays unknown until Finder reports another change.
const SETTLE_READS: u32 = 15;

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What filters may know. Unknown always means: leave the key alone.
#[derive(Debug, Default)]
pub struct Cache {
    pub focus: Focus,
    menus: u32,
    button_down: bool,
}

impl Cache {
    pub fn allows(&self, places: &[Focus]) -> bool {
        self.menus == 0 && !self.button_down && self.focus != Focus::Unknown && places.contains(&self.focus)
    }

    /// Every filter reports the mouse, so a key pressed during a drag is left alone.
    pub fn note(&mut self, input: &Input) {
        match input {
            Input::MouseDown { button: MouseButton::Left, .. } => self.button_down = true,
            Input::MouseUp { button: MouseButton::Left, .. } | Input::MouseMoved { .. } => self.button_down = false,
            _ => {}
        }
    }

    fn menu(&mut self, opened: bool) {
        self.menus = if opened { self.menus + 1 } else { self.menus.saturating_sub(1) };
    }
}

enum Message {
    Refresh,
    /// Finder came to the front or started again.
    Attach,
}

#[derive(Default)]
struct Tracker {
    users: BTreeSet<FeatureId>,
    worker: Option<Sender<Message>>,
    /// Tells a worker that a newer one took over.
    generation: u64,
}

#[derive(Default)]
pub struct Ctx {
    pub cache: Mutex<Cache>,
    keys: Mutex<HashMap<char, u16>>,
    tracker: Mutex<Tracker>,
    /// The feature that owns the plain Delete key.
    delete_key: Mutex<Option<FeatureId>>,
    /// Until then a Finder activation is our own doing.
    quiet_until: Mutex<Option<Instant>>,
    opening: Mutex<()>,
}

impl Ctx {
    pub fn acquire(self: &Arc<Self>, id: FeatureId) -> Result<()> {
        let mut tracker = lock(&self.tracker);
        tracker.users.insert(id);
        if tracker.worker.is_none() {
            let (tx, rx) = mpsc::channel();
            tracker.generation += 1;
            let (ctx, own, generation) = (self.clone(), tx.clone(), tracker.generation);
            std::thread::Builder::new()
                .name("nitfix-finder-focus".into())
                .spawn(move || ctx.follow(&rx, own, generation))?;
            tracker.worker = Some(tx);
        }
        Ok(())
    }

    pub fn release(&self, id: FeatureId) {
        let mut tracker = lock(&self.tracker);
        tracker.users.remove(&id);
        if tracker.users.is_empty()
            && let Some(worker) = tracker.worker.take()
        {
            // The observer holds another sender, so the worker needs to be told.
            let _ = worker.send(Message::Attach);
        }
    }

    pub fn on_signal(&self, signal: &Signal) {
        if let Signal::AppLaunched { bundle, .. }
        | Signal::AppActivated { bundle, .. }
        | Signal::AppTerminated { bundle, .. } = signal
            && bundle == FINDER
            && let Some(worker) = &lock(&self.tracker).worker
        {
            let _ = worker.send(Message::Attach);
        }
    }

    /// Keeps the cache in step with Finder. Runs on its own thread so a slow Finder never holds
    /// up the engine or the input tap.
    fn follow(self: &Arc<Self>, messages: &Receiver<Message>, own: Sender<Message>, generation: u64) {
        let mut watched: Option<(i32, Observer)> = None;
        let mut next = Message::Attach;
        let mut settle = SETTLE_READS;
        loop {
            {
                let tracker = lock(&self.tracker);
                if tracker.worker.is_none() {
                    *lock(&self.cache) = Cache::default();
                    return;
                }
                if tracker.generation != generation {
                    return;
                }
            }
            if matches!(next, Message::Attach) {
                self.attach(&mut watched, &own);
                match finder_events::command_keys() {
                    Ok(keys) if !keys.is_empty() => *lock(&self.keys) = keys,
                    Ok(_) => {}
                    Err(problem) => log::error(format_args!("reading the keyboard layout failed: {problem:#}")),
                }
            }
            let focus = view::focus();
            lock(&self.cache).focus = focus;
            // A window that is still opening has no readable focus yet, and Finder sends nothing when it does.
            settle = if focus == Focus::Unknown { settle.saturating_sub(1) } else { SETTLE_READS };
            next = if watched.is_some() && settle > 0 && focus == Focus::Unknown {
                match messages.recv_timeout(SETTLE) {
                    Ok(message) => message,
                    Err(RecvTimeoutError::Timeout) => Message::Refresh,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            } else if watched.is_some() {
                settle = SETTLE_READS;
                match messages.recv() {
                    Ok(message) => message,
                    Err(_) => return,
                }
            } else {
                match messages.recv_timeout(RETRY) {
                    Err(RecvTimeoutError::Disconnected) => return,
                    Ok(_) | Err(RecvTimeoutError::Timeout) => Message::Attach,
                }
            };
            while let Ok(message) = messages.try_recv() {
                if matches!(message, Message::Attach) {
                    next = message;
                }
            }
        }
    }

    fn attach(self: &Arc<Self>, watched: &mut Option<(i32, Observer)>, own: &Sender<Message>) {
        let pid = apps::find(FINDER).first().map(|app| app.pid);
        if watched.as_ref().map(|(pid, _)| *pid) == pid && pid.is_some() {
            return;
        }
        *watched = None;
        lock(&self.cache).menus = 0;
        let Some(pid) = pid else { return };
        let (ctx, own) = (Arc::downgrade(self), own.clone());
        let observer = Observer::new(pid, move |_, name| {
            if let ("AXMenuOpened" | "AXMenuClosed", Some(ctx)) = (name, ctx.upgrade()) {
                lock(&ctx.cache).menu(name == "AXMenuOpened");
            }
            let _ = own.send(Message::Refresh);
        });
        let Ok(observer) = observer else { return };
        let names = [
            "AXFocusedUIElementChanged",
            "AXFocusedWindowChanged",
            "AXMainWindowChanged",
            "AXMenuOpened",
            "AXMenuClosed",
        ];
        if names.iter().all(|name| observer.add(None, name).is_ok()) {
            *watched = Some((pid, observer));
        }
    }

    /// The final check on the engine thread before a key gets a new meaning.
    pub fn live(&self, places: &[Focus]) -> bool {
        let focus = view::focus();
        let menus = {
            let mut cache = lock(&self.cache);
            cache.focus = focus;
            cache.menus
        };
        menus == 0 && places.contains(&focus) && !view::launcher_open()
    }

    /// The key that types a letter with Command, or its place on a US keyboard.
    pub fn key(&self, letter: char) -> Key {
        Key(lock(&self.keys).get(&letter).copied().unwrap_or_else(|| us_key(letter)))
    }

    pub fn has_key(&self, letter: char) -> bool {
        let keys = lock(&self.keys);
        keys.is_empty() || keys.contains_key(&letter)
    }

    pub fn press(&self, letter: char, mods: Mods) {
        tap(self.key(letter), mods);
    }

    /// Delete to Trash and Delete to go back exclude each other.
    pub fn claim_delete(&self, id: FeatureId) -> Result<()> {
        let mut owner = lock(&self.delete_key);
        match *owner {
            Some(other) if other != id => bail!("Turn off {} first", other.descriptor().title),
            _ => *owner = Some(id),
        }
        Ok(())
    }

    pub fn free_delete(&self, id: FeatureId) {
        let mut owner = lock(&self.delete_key);
        if *owner == Some(id) {
            *owner = None;
        }
    }

    pub fn keep_quiet(&self, time: Duration) {
        *lock(&self.quiet_until) = Some(Instant::now() + time);
    }

    pub fn is_quiet(&self) -> bool {
        lock(&self.quiet_until).is_some_and(|until| Instant::now() < until)
    }

    /// Opens a window when Finder has none. Two features asking at once still open only one.
    pub fn ensure_window(&self) -> Result<()> {
        let _one = lock(&self.opening);
        if finder_events::window_count()? == 0 {
            finder_events::new_window(None)?;
        }
        Ok(())
    }
}

pub fn tap(key: Key, mods: Mods) {
    synth::post(&[Synth::KeyTap { key, mods }]);
}

fn us_key(letter: char) -> u16 {
    const KEYS: [(char, u16); 28] = [
        ('a', 0),
        ('b', 11),
        ('c', 8),
        ('d', 2),
        ('e', 14),
        ('f', 3),
        ('g', 5),
        ('h', 4),
        ('i', 34),
        ('j', 38),
        ('k', 40),
        ('l', 37),
        ('m', 46),
        ('n', 45),
        ('o', 31),
        ('p', 35),
        ('q', 12),
        ('r', 15),
        ('s', 1),
        ('t', 17),
        ('u', 32),
        ('v', 9),
        ('w', 13),
        ('x', 7),
        ('y', 16),
        ('z', 6),
        ('[', 33),
        (']', 30),
    ];
    KEYS.iter().find(|(known, _)| *known == letter).map_or(u16::MAX, |(_, key)| *key)
}

type Job = Box<dyn FnOnce() -> Result<()> + Send>;

/// Runs slow work of one feature in order, off the engine thread.
#[derive(Clone)]
pub struct Lane(Sender<Job>);

impl Lane {
    pub fn new(id: FeatureId) -> Self {
        let (tx, jobs) = mpsc::channel::<Job>();
        let spawned = std::thread::Builder::new().name("nitfix-finder-work".into()).spawn(move || {
            for job in jobs {
                if let Err(problem) = job() {
                    log::error(format_args!("{}: {problem:#}", id.slug()));
                }
            }
        });
        if let Err(problem) = spawned {
            log::error(format_args!("{}: {problem}", id.slug()));
        }
        Self(tx)
    }

    pub fn run(&self, job: impl FnOnce() -> Result<()> + Send + 'static) {
        let _ = self.0.send(Box::new(job));
    }
}

/// Asks again until `ready` answers or the time is up.
pub fn poll<T>(limit: Duration, mut ready: impl FnMut() -> Option<T>) -> Option<T> {
    let end = Instant::now() + limit;
    loop {
        if let Some(found) = ready() {
            return Some(found);
        }
        if Instant::now() >= end {
            return None;
        }
        std::thread::sleep(Duration::from_millis(60));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_left_alone_in_menus_drags_and_unknown_places() {
        let down = Input::MouseDown { button: MouseButton::Left, at: (0.0, 0.0), mods: Mods::default(), clicks: 1 };
        let up = Input::MouseUp { button: MouseButton::Left, at: (0.0, 0.0), mods: Mods::default() };
        let mut cache = Cache::default();
        assert!(!cache.allows(&[Focus::Files, Focus::Unknown]));
        cache.focus = Focus::Files;
        assert!(cache.allows(&[Focus::Files]));
        assert!(!cache.allows(&[Focus::Desktop]));
        cache.note(&down);
        assert!(!cache.allows(&[Focus::Files]));
        cache.note(&up);
        assert!(cache.allows(&[Focus::Files]));
        // A submenu closes before its parent.
        cache.menu(true);
        cache.menu(true);
        cache.menu(false);
        assert!(!cache.allows(&[Focus::Files]));
        cache.menu(false);
        cache.menu(false);
        assert!(cache.allows(&[Focus::Files]));
    }

    #[test]
    fn only_one_feature_owns_the_delete_key() {
        let ctx = Ctx::default();
        let (trash, back) = (FeatureId::DeleteKeyTrash, FeatureId::DeleteKeyBack);
        assert!(ctx.claim_delete(trash).is_ok() && ctx.claim_delete(trash).is_ok());
        assert!(ctx.claim_delete(back).is_err());
        ctx.free_delete(back);
        assert!(ctx.claim_delete(back).is_err());
        ctx.free_delete(trash);
        assert!(ctx.claim_delete(back).is_ok());
    }
}
