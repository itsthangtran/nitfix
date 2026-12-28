//! Hops to the main queue. AppKit and Carbon calls live behind these.

use crate::log;
use anyhow::{Result, anyhow};
use dispatch2::DispatchQueue;
use objc2::MainThreadMarker;
use objc2_core_foundation::{CFRunLoop, kCFRunLoopDefaultMode};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    time::{Duration, Instant},
};

const CALL_TIMEOUT: Duration = Duration::from_secs(5);

fn is_main() -> bool {
    MainThreadMarker::new().is_some()
}

/// Queues `work` on the main thread and returns at once.
pub fn run(work: impl FnOnce() + Send + 'static) {
    DispatchQueue::main().exec_async(move || {
        if catch_unwind(AssertUnwindSafe(work)).is_err() {
            log::error("work on the main thread panicked");
        }
    });
}

/// Runs `work` on the main thread and waits for its result. Fails instead of hanging when the
/// main thread stays busy for five seconds; the work is then skipped if it has not begun.
pub fn call<R: Send + 'static>(work: impl FnOnce() -> R + Send + 'static) -> Result<R> {
    if is_main() {
        return Ok(work());
    }
    let (tx, rx) = mpsc::channel();
    let abandoned = Arc::new(AtomicBool::new(false));
    let skip = abandoned.clone();
    run(move || {
        if !skip.load(Ordering::Acquire) {
            let _ = tx.send(work());
        }
    });
    rx.recv_timeout(CALL_TIMEOUT).map_err(|error| {
        abandoned.store(true, Ordering::Release);
        match error {
            RecvTimeoutError::Timeout => anyhow!("The main thread did not respond"),
            RecvTimeoutError::Disconnected => anyhow!("The main thread failed to finish the work"),
        }
    })
}

/// Waits for a reply. On the main thread it keeps the run loop turning, so a worker that needs
/// the main thread to produce the reply cannot deadlock.
pub fn wait<T>(rx: &Receiver<T>, timeout: Duration) -> Option<T> {
    if !is_main() {
        return rx.recv_timeout(timeout).ok();
    }
    let deadline = Instant::now() + timeout;
    loop {
        match rx.recv_timeout(Duration::from_millis(5)) {
            Ok(value) => return Some(value),
            Err(RecvTimeoutError::Disconnected) => return None,
            Err(RecvTimeoutError::Timeout) if Instant::now() >= deadline => return None,
            Err(RecvTimeoutError::Timeout) => {
                // SAFETY: A constant that CoreFoundation sets before our code runs and never changes.
                CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, 0.01, true);
            }
        }
    }
}

/// Moves a value that Apple documents as usable or releasable on another thread.
pub(crate) struct AssertSend<T>(T);

// SAFETY: `new` is the only way to make one, and its caller promises that `T` may move.
unsafe impl<T> Send for AssertSend<T> {}

impl<T> AssertSend<T> {
    /// # Safety
    /// The caller guarantees that `value` may be used and dropped on every thread it is moved to.
    pub unsafe fn new(value: T) -> Self {
        Self(value)
    }

    pub fn get(&self) -> &T {
        &self.0
    }

    pub fn into_inner(self) -> T {
        self.0
    }
}
