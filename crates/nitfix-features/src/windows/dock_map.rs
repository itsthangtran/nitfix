//! Where the Dock's tiles are, kept fresh in the background for the click filter.

use nitfix_core::{Input, Signal};
use nitfix_platform::{
    Rect,
    dock::{self, Tile},
    log, screens,
};
use std::{
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};

/// Tiles grow and move while the pointer is this close to a display edge.
const REACH: f64 = 170.0;
/// The least time between two looks while the pointer moves.
const PACE: Duration = Duration::from_millis(60);
const FOLLOW_UPS: [Duration; 3] = [Duration::from_millis(150), Duration::from_millis(600), Duration::from_millis(1800)];

#[derive(Default)]
pub struct Tiles {
    apps: Vec<Tile>,
    /// The parts of each display that the Dock never reaches.
    calm: Vec<Rect>,
}

impl Tiles {
    pub fn at(&self, at: (f64, f64)) -> Option<&Tile> {
        self.apps.iter().find(|tile| tile.frame.contains(at))
    }
}

pub struct DockMap {
    tiles: Arc<Mutex<Arc<Tiles>>>,
    wake: Sender<bool>,
    last_move: Mutex<Option<Instant>>,
}

impl DockMap {
    /// Follows the Dock until the last user drops it.
    pub fn start() -> Arc<Self> {
        let (wake, woken) = mpsc::channel();
        let tiles = Arc::new(Mutex::new(Arc::default()));
        let state = tiles.clone();
        if let Err(error) =
            std::thread::Builder::new().name("nitfix-dock".into()).spawn(move || refresh(&state, &woken))
        {
            log::error(format_args!("the Dock cannot be tracked: {error}"));
        }
        let map = Arc::new(Self { tiles, wake, last_move: Mutex::new(None) });
        map.touch();
        map
    }

    #[cfg(test)]
    pub fn fixed(tile: Tile) -> Arc<Self> {
        let tiles = Tiles { apps: vec![tile], calm: Vec::new() };
        Arc::new(Self {
            tiles: Arc::new(Mutex::new(Arc::new(tiles))),
            wake: mpsc::channel().0,
            last_move: Mutex::new(None),
        })
    }

    pub fn tiles(&self) -> Arc<Tiles> {
        self.tiles.lock().map(|tiles| tiles.clone()).unwrap_or_default()
    }

    pub fn touch(&self) {
        let _ = self.wake.send(true);
    }

    pub fn signal(&self, signal: &Signal) {
        if matches!(
            signal,
            Signal::AppLaunched { .. } | Signal::AppTerminated { .. } | Signal::AppActivated { .. } | Signal::DidWake
        ) {
            self.touch();
        }
    }

    /// Filters pass on everything they see; only movement near an edge causes a look.
    pub fn observe(&self, input: &Input) {
        let Input::MouseMoved { at } = input else { return };
        if self.tiles().calm.iter().any(|calm| calm.contains(*at)) {
            return;
        }
        let mut last = self.last_move.lock().unwrap_or_else(|broken| broken.into_inner());
        if last.is_none_or(|last| last.elapsed() >= PACE) {
            *last = Some(Instant::now());
            self.touch();
        }
    }
}

impl Drop for DockMap {
    fn drop(&mut self) {
        let _ = self.wake.send(false);
    }
}

fn refresh(state: &Mutex<Arc<Tiles>>, woken: &Receiver<bool>) {
    let mut due: Vec<Instant> = Vec::new();
    loop {
        let message = match due.first() {
            None => woken.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(at) => woken.recv_timeout(at.saturating_duration_since(Instant::now())),
        };
        match message {
            Ok(true) => due = FOLLOW_UPS.iter().map(|delay| Instant::now() + *delay).collect(),
            Err(RecvTimeoutError::Timeout) => due.retain(|at| *at > Instant::now()),
            Ok(false) | Err(RecvTimeoutError::Disconnected) => return,
        }
        // Moves that came in during the last look need only one more.
        while let Ok(go) = woken.try_recv() {
            if !go {
                return;
            }
        }
        let calm = screens::all().map(|all| all.iter().map(|screen| inset(screen.frame)).collect()).unwrap_or_default();
        let tiles = Arc::new(Tiles { apps: dock::tiles(), calm });
        if let Ok(mut state) = state.lock() {
            *state = tiles;
        }
    }
}

fn inset(frame: Rect) -> Rect {
    Rect { x: frame.x + REACH, y: frame.y, width: frame.width - REACH * 2.0, height: frame.height - REACH }
}
