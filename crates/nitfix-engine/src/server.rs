//! The socket that `nitfixctl`, the Finder extension and Shortcuts talk to.

use crate::{
    client,
    handle::StartError,
    runtime::{Command, MENU_BUDGET},
};
use anyhow::{Context, Result, anyhow};
use nitfix_core::ipc::{Request, Response};
use nitfix_platform::log;
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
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
    /// Fails with `AlreadyRunning` when another copy answers on the socket.
    pub fn start(socket: PathBuf, commands: Sender<Command>) -> Result<Self, StartError> {
        if UnixStream::connect(&socket).is_ok() {
            return Err(match client::exchange(&socket, &Request::Ping, IO_TIMEOUT) {
                Ok(Response::Pong { pid, .. }) => StartError::AlreadyRunning { pid },
                _ => StartError::Other(anyhow!("Another copy of Nitfix is running but does not respond")),
            });
        }
        let listener = bind(&socket).context("The control socket could not be created")?;
        let stopping = Arc::new(AtomicBool::new(false));
        let stop = stopping.clone();
        let thread = std::thread::Builder::new()
            .name("nitfix-ipc".into())
            .spawn(move || accept(&listener, &commands, &stop))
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
        // Wakes the blocked accept.
        let woken = UnixStream::connect(&self.socket).is_ok();
        if let Some(thread) = self.thread.take().filter(|_| woken) {
            let _ = thread.join();
        }
        if woken && let Err(error) = fs::remove_file(&self.socket) {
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

fn accept(listener: &UnixListener, commands: &Sender<Command>, stopping: &AtomicBool) {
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
        let commands = commands.clone();
        let spawned = std::thread::Builder::new().name("nitfix-ipc-client".into()).spawn(move || {
            let _slot = slot;
            if let Err(error) = converse(&stream, &commands) {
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

fn converse(stream: &UnixStream, commands: &Sender<Command>) -> Result<()> {
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    let mut line = String::new();
    BufReader::new(stream.take(MAX_REQUEST)).read_line(&mut line)?;
    if line.is_empty() {
        return Ok(());
    }
    let response = match serde_json::from_str(&line) {
        Ok(request) => respond(request, commands),
        Err(error) => Response::Error { message: format!("Unreadable request: {error}") },
    };
    send(stream, &response)
}

fn respond(request: Request, commands: &Sender<Command>) -> Response {
    let quitting = || Response::Error { message: "Nitfix is quitting".into() };
    match request {
        // Answered here so that a busy engine still counts as running.
        Request::Ping => Response::Pong { version: env!("CARGO_PKG_VERSION").into(), pid: std::process::id() },
        Request::FinderMenu { invocation } => {
            let deadline = Instant::now() + MENU_BUDGET;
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
