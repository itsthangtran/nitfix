//! Runs work off the engine thread and tells the user when it fails.

use crate::tickets::Ticket;
use anyhow::{Result, anyhow};
use nitfix_core::Output;
use nitfix_platform::{log, panels};
use serde_json::Value;
use std::{fmt, sync::mpsc, thread, time::Duration};

/// How long the engine waits before it lets a job finish on its own.
const PATIENCE: Duration = Duration::from_millis(150);

/// Ends a job without an alert, because the user already knows.
#[derive(Debug)]
pub struct Cancelled;

impl fmt::Display for Cancelled {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("Cancelled")
    }
}

impl std::error::Error for Cancelled {}

/// Quick jobs return their result; slower ones return nothing now and finish in the background.
/// With `args.ticket` the caller polls for the result, so a failure goes there and not to an alert.
pub fn run(
    title: &'static str,
    args: &Value,
    work: impl FnOnce() -> Result<Output> + Send + 'static,
) -> Result<Output> {
    if let Some(ticket) = Ticket::open(args) {
        thread::Builder::new().name("nitfix-file-job".into()).spawn(move || ticket.close(work()))?;
        return Ok(Output::default());
    }
    let (tx, rx) = mpsc::channel();
    thread::Builder::new().name("nitfix-file-job".into()).spawn(move || {
        let result = match work() {
            Err(error) if error.is::<Cancelled>() => Ok(Output::default()),
            Err(error) => {
                let message = format!("{error:#}");
                log::error(format_args!("{title}: {message}"));
                panels::alert(title, &message);
                Err(message)
            }
            Ok(output) => Ok(output),
        };
        // Nobody listens once the wait is over.
        let _ = tx.send(result);
    })?;
    match rx.recv_timeout(PATIENCE) {
        Ok(result) => result.map_err(|message| anyhow!(message)),
        Err(mpsc::RecvTimeoutError::Timeout) => Ok(Output::default()),
        Err(mpsc::RecvTimeoutError::Disconnected) => Err(anyhow!("{title} stopped after an internal error")),
    }
}

/// Runs work without a result, such as refreshing a cache.
pub fn background(work: impl FnOnce() + Send + 'static) {
    if let Err(error) = thread::Builder::new().name("nitfix-file-task".into()).spawn(work) {
        log::error(format_args!("a background task did not start: {error}"));
    }
}

/// Gives up on work that a slow disk or service holds back, so a menu never waits for it.
pub fn within<T: Send + 'static>(limit: Duration, work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    background(move || {
        let _ = tx.send(work());
    });
    rx.recv_timeout(limit).ok()
}
