//! The engine as the app sees it.

use crate::{
    client, features,
    gate::{Gate, OwnParts},
    host::EngineHost,
    runtime::{Command, OnChange, Runtime, Snapshot, log_error},
    server::Server,
    store::Store,
    system::{Mac, System},
};
use anyhow::{Context, Result, anyhow};
use nitfix_core::{
    Feature, FeatureId, Output, Permission,
    ipc::{FeatureState, Request, Response},
    settings::Hotkey,
};
use nitfix_platform::{log, main_thread, paths, permissions};
use serde_json::Value;
use std::{
    fmt,
    fs::DirBuilder,
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

const PERMISSION_POLL: Duration = Duration::from_secs(2);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug)]
pub enum StartError {
    /// Another copy of the app owns the socket.
    AlreadyRunning,
    Other(anyhow::Error),
}

impl fmt::Display for StartError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyRunning => out.write_str("Nitfix is already running"),
            Self::Other(error) => write!(out, "{error:#}"),
        }
    }
}

impl std::error::Error for StartError {}

impl From<anyhow::Error> for StartError {
    fn from(error: anyhow::Error) -> Self {
        Self::Other(error)
    }
}

pub struct Engine;

pub struct Started {
    pub engine: EngineHandle,
    /// Nobody has chosen features of this version yet. Settings of 0.1 can hold only features that are gone.
    pub first_run: bool,
}

/// What a test replaces.
pub(crate) struct Parts {
    pub features: Vec<Box<dyn Feature>>,
    pub dir: PathBuf,
    pub socket: PathBuf,
    pub system: Box<dyn System>,
    pub gate: Arc<dyn Gate>,
    pub poll: Duration,
}

impl Engine {
    /// Loads settings and starts every enabled feature in the background. `on_change` gets each
    /// new snapshot on the engine thread, so hand it to the interface and return.
    pub fn start(on_change: impl Fn(Arc<Vec<FeatureState>>) + Send + Sync + 'static) -> Result<Started, StartError> {
        let parts = Parts {
            features: features(),
            dir: paths::support_dir(),
            socket: client::socket_path(),
            system: Box::new(Mac),
            gate: Arc::new(OwnParts::default()),
            poll: PERMISSION_POLL,
        };
        Self::start_with(parts, Box::new(on_change))
    }

    pub(crate) fn start_with(parts: Parts, on_change: OnChange) -> Result<Started, StartError> {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&parts.dir)
            .with_context(|| format!("{} could not be created", parts.dir.display()))?;
        let (commands, received) = mpsc::channel();
        // First, so a second copy never touches the settings.
        let server = Server::start(parts.socket, commands.clone(), parts.gate)?;
        let store = Store::load(parts.dir.join("settings.json"))?;
        let first_run = store.is_new();
        let host = EngineHost::new(commands.clone(), parts.system, store);
        let runtime = Runtime::new(parts.features, host, received, on_change, parts.poll);
        let snapshot = runtime.snapshot();
        std::thread::Builder::new()
            .name("nitfix-engine".into())
            .spawn(move || runtime.serve())
            .context("The engine thread could not start")?;
        let engine = EngineHandle(Arc::new(Inner { commands, snapshot, server: Mutex::new(Some(server)) }));
        Ok(Started { engine, first_run })
    }
}

struct Inner {
    commands: mpsc::Sender<Command>,
    snapshot: Arc<Mutex<Snapshot>>,
    server: Mutex<Option<Server>>,
}

/// Cheap to clone. Calls return at once unless noted; results show up in the next snapshot.
#[derive(Clone)]
pub struct EngineHandle(Arc<Inner>);

impl EngineHandle {
    /// Every feature of this build, in catalog order.
    pub fn snapshot(&self) -> Arc<Vec<FeatureState>> {
        self.0.snapshot.lock().map(|snapshot| snapshot.clone()).unwrap_or_default()
    }

    pub fn set_enabled(&self, id: FeatureId, on: bool) {
        self.change(id, Request::Enable { id, on });
    }

    /// Turns on everything chosen on the first screen.
    pub fn turn_on(&self, ids: Vec<FeatureId>) {
        // Fails only while the app quits.
        let _ = self.0.commands.send(Command::TurnOn(ids));
    }

    /// Replaces the whole options object; `Null` goes back to the defaults.
    pub fn set_options(&self, id: FeatureId, options: Value) {
        self.change(id, Request::SetOptions { id, options });
    }

    /// A shortcut that cannot be used is not saved; `problem` then says why.
    pub fn set_hotkey(&self, id: FeatureId, hotkey: Option<Hotkey>) {
        self.change(id, Request::SetHotkey { id, hotkey });
    }

    /// `done` runs on the engine thread.
    pub fn run(&self, id: FeatureId, done: impl FnOnce(Result<Output>) + Send + 'static) {
        self.request(Request::Run { id }, move |response| {
            done(match response {
                Response::Output { output } => Ok(output),
                Response::Error { message } => Err(anyhow!(message)),
                other => Err(anyhow!("Unexpected answer: {other:?}")),
            });
        });
    }

    /// Whether an action with two states is on. `done` runs on the engine thread.
    pub fn state(&self, id: FeatureId, done: impl FnOnce(Result<Option<bool>>) + Send + 'static) {
        self.request(Request::State { id }, move |response| {
            done(match response {
                Response::State { on } => Ok(on),
                Response::Error { message } => Err(anyhow!(message)),
                other => Err(anyhow!("Unexpected answer: {other:?}")),
            });
        });
    }

    /// Every permission and whether it is granted now.
    pub fn permissions(&self) -> Vec<(Permission, bool)> {
        permissions::ALL.iter().map(|permission| (*permission, permissions::check(*permission))).collect()
    }

    pub fn request_permission(&self, permission: Permission) {
        if let Err(error) = permissions::request(permission) {
            log::error(format_args!("permission request failed: {error:#}"));
        }
    }

    pub fn open_permission_settings(&self, permission: Permission) {
        if let Err(error) = permissions::open_settings(permission) {
            log::error(format_args!("settings did not open: {error:#}"));
        }
    }

    /// Disables every feature so the Mac is as before, keeps saved settings, and blocks until
    /// done. Later calls on any clone do nothing.
    pub fn shutdown(&self) {
        let server = self.0.server.lock().ok().and_then(|mut server| server.take());
        drop(server);
        let (tx, rx) = mpsc::channel();
        if self.0.commands.send(Command::Shutdown(tx)).is_ok() && main_thread::wait(&rx, SHUTDOWN_TIMEOUT).is_none() {
            log::error("features were not all disabled before quitting");
        }
    }

    fn change(&self, id: FeatureId, request: Request) {
        self.request(request, move |response| log_error(id, &response));
    }

    pub(crate) fn request(&self, request: Request, reply: impl FnOnce(Response) + Send + 'static) {
        if let Err(mpsc::SendError(Command::Request(_, reply))) =
            self.0.commands.send(Command::Request(request, Box::new(reply)))
        {
            reply(Response::Error { message: "Nitfix is quitting".into() });
        }
    }
}
