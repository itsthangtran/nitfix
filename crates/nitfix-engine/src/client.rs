//! Talks to a running copy of the app.

use anyhow::{Context, Result, bail};
use nitfix_core::ipc::{Request, Response, SOCKET};
use nitfix_platform::paths;
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    time::Duration,
};

/// Slightly longer than the server allows an action to take.
const REPLY_TIMEOUT: Duration = Duration::from_secs(130);

pub fn socket_path() -> PathBuf {
    paths::home().join(SOCKET)
}

/// Sends one request to the running app and returns its answer.
pub fn send(request: &Request) -> Result<Response> {
    exchange(&socket_path(), request, REPLY_TIMEOUT)
}

pub(crate) fn exchange(socket: &Path, request: &Request, timeout: Duration) -> Result<Response> {
    let mut stream = UnixStream::connect(socket).context("Nitfix is not running")?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    let mut line = serde_json::to_vec(request)?;
    line.push(b'\n');
    stream.write_all(&line)?;
    let mut reply = String::new();
    if BufReader::new(stream).read_line(&mut reply).context("Nitfix did not answer")? == 0 {
        bail!("Nitfix closed the connection");
    }
    serde_json::from_str(&reply).context("Nitfix sent an unreadable answer")
}
