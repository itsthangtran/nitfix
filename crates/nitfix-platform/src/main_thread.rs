//! Hops to the main queue. AppKit and Carbon calls live behind these.

use crate::log;
use anyhow::{Result, anyhow};
use dispatch2::DispatchQueue;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSEventMask, NSEventSubtype};
use objc2_core_foundation::{CFRunLoop, kCFRunLoopDefaultMode};
use objc2_foundation::{NSDate, NSDefaultRunLoopMode};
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

pub fn is_main() -> bool {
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
                CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, 0.01, true);
            }
        }
    }
}

/// Lets the app give up its focus first, for at most `limit`. A click on its menu bar icon takes
/// the focus away, and AppKit closes a menu that is already open when that news arrives. Every
/// other event stays queued in its place.
pub fn finish_deactivating(limit: Duration) {
    let Some(main) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(main);
    if !app.isActive() {
        return;
    }
    let deadline = NSDate::dateWithTimeIntervalSinceNow(limit.as_secs_f64());
    let next = |take| {
        app.nextEventMatchingMask_untilDate_inMode_dequeue(
            NSEventMask::AppKitDefined,
            Some(&deadline),
            unsafe { NSDefaultRunLoopMode },
            take,
        )
    };
    if next(false).is_some_and(|event| event.subtype() == NSEventSubtype::ApplicationDeactivated)
        && let Some(event) = next(true)
    {
        app.sendEvent(&event);
    }
}

/// Moves a value that Apple documents as usable or releasable on another thread.
pub(crate) struct AssertSend<T>(T);

unsafe impl<T> Send for AssertSend<T> {}

impl<T> AssertSend<T> {
    /// # Safety
    /// The caller guarantees `value` may be used on the thread that takes it out.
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
