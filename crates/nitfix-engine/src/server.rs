//! The socket that the Finder extension and Shortcuts talk to, and `nitfixctl` in control builds.

use crate::{
    gate::{self, Gate},
    handle::StartError,
    runtime::{Command, MENU_BUDGET},
};
use anyhow::{Context, Result};
use nitfix_core::ipc::{Request, Response};
use nitfix_platform::{log, peer};
use std::{
    fs,
    io::{BufRead, BufReader, ErrorKind, Read, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Sender},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

const MAX_CONNECTIONS: usize = 8;
const MAX_REQUEST: u64 = 8 * 1024 * 1024;
const IO_TIMEOUT: Duration = Duration::from_secs(5);
const RUN_TIMEOUT: Duration = Duration::from_secs(120);

pub(crate) struct Server {
    socket: PathBuf,
    stopping: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Server {
    /// Fails with `AlreadyRunning` when another copy listens on the socket.
    pub fn start(socket: PathBuf, commands: Sender<Command>, gate: Arc<dyn Gate>) -> Result<Self, StartError> {
        if let Ok(stream) = UnixStream::connect(&socket) {
            // No request, because the other copy only answers its own extensions.
            let pid = peer::pid(&stream).context("Another copy of Nitfix is running")?;
            return Err(StartError::AlreadyRunning { pid });
        }
        let listener = bind(&socket).context("The control socket could not be created")?;
        let stopping = Arc::new(AtomicBool::new(false));
        let stop = stopping.clone();
        let thread = std::thread::Builder::new()
            .name("nitfix-ipc".into())
            .spawn(move || accept(&listener, &commands, &stop, &gate))
            .context("The control thread could not start")?;
        Ok(Self { socket, stopping, thread: Some(thread) })
    }
}

fn bind(socket: &Path) -> Result<UnixListener> {
    if socket.symlink_metadata().is_ok() {
        fs::remove_file(socket)?;
    }
    let listener = UnixListener::bind(socket)?;
    fs::set_permissions(socket, fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Release);
        // Wakes the blocked accept. A refusal means another connection woke it first.
        let ends = match UnixStream::connect(&self.socket) {
            Ok(_) => true,
            Err(error) => error.kind() == ErrorKind::ConnectionRefused,
        };
        if let Some(thread) = self.thread.take().filter(|_| ends) {
            let _ = thread.join();
        }
        if ends && let Err(error) = fs::remove_file(&self.socket) {
            log::error(format_args!("control socket was not removed: {error}"));
        }
    }
}

struct Slot(Arc<AtomicUsize>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

fn accept(listener: &UnixListener, commands: &Sender<Command>, stopping: &AtomicBool, gate: &Arc<dyn Gate>) {
    gate.prepare();
    let active = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        if stopping.load(Ordering::Acquire) {
            return;
        }
        let stream = match stream {
            Ok(stream) => stream,
            Err(error) => {
                log::error(format_args!("control connection failed: {error}"));
                // Out of file descriptors fails again at once.
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
        };
        active.fetch_add(1, Ordering::AcqRel);
        let slot = Slot(active.clone());
        if active.load(Ordering::Acquire) > MAX_CONNECTIONS {
            let _ = send(&stream, &Response::Error { message: "Too many requests at once".into() });
            continue;
        }
        let (commands, gate) = (commands.clone(), gate.clone());
        let spawned = std::thread::Builder::new().name("nitfix-ipc-client".into()).spawn(move || {
            let _slot = slot;
            if let Err(error) = converse(&stream, &commands, &*gate) {
                log::error(format_args!("control request failed: {error:#}"));
            }
        });
        if let Err(error) = spawned {
            log::error(format_args!("control request was dropped: {error}"));
        }
    }
}

fn send(mut stream: &UnixStream, response: &Response) -> Result<()> {
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    let mut line = serde_json::to_vec(response)?;
    line.push(b'\n');
    Ok(stream.write_all(&line)?)
}

fn converse(stream: &UnixStream, commands: &Sender<Command>, gate: &dyn Gate) -> Result<()> {
    let start = Instant::now();
    if let Err(error) = gate.admit(stream) {
        log::error(format_args!("control connection refused: {error:#}"));
        return send(
            stream,
            &Response::Error { message: "Nitfix only accepts requests from its own extensions".into() },
        );
    }
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    let mut line = String::new();
    BufReader::new(stream.take(MAX_REQUEST)).read_line(&mut line)?;
    if line.is_empty() {
        return Ok(());
    }
    let response = match serde_json::from_str(&line) {
        Ok(request) => respond(request, commands, gate, start),
        Err(error) => Response::Error { message: format!("Unreadable request: {error}") },
    };
    send(stream, &response)
}

fn respond(mut request: Request, commands: &Sender<Command>, gate: &dyn Gate, start: Instant) -> Response {
    let quitting = || Response::Error { message: "Nitfix is quitting".into() };
    if !gate.is_unattended()
        && let Some(question) = gate::question(&mut request)
    {
        match gate.confirm(&question) {
            Ok(true) => {}
            Ok(false) => return Response::Error { message: "Cancelled".into() },
            Err(error) => return Response::Error { message: format!("{error:#}") },
        }
    }
    match request {
        // Answered here so that a busy engine still counts as running.
        Request::Ping => Response::Pong { version: env!("CARGO_PKG_VERSION").into(), pid: std::process::id() },
        Request::FinderMenu { invocation } => {
            let deadline = start + MENU_BUDGET;
            let (sink, menu) = mpsc::channel();
            if commands.send(Command::Menu { invocation, deadline, sink }).is_err() {
                return quitting();
            }
            let mut entries = Vec::new();
            while let Ok(mut more) = menu.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                entries.append(&mut more);
            }
            Response::Menu { entries }
        }
        request => {
            let (tx, rx) = mpsc::channel();
            let reply = Box::new(move |response| {
                let _ = tx.send(response);
            });
            if commands.send(Command::Request(request, reply)).is_err() {
                return quitting();
            }
            rx.recv_timeout(RUN_TIMEOUT)
                .unwrap_or_else(|_| Response::Error { message: "Nitfix took too long to answer".into() })
        }
    }
}
