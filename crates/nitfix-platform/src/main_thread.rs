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
    run_on(DispatchQueue::main(), work);
}

fn run_on(queue: &DispatchQueue, work: impl FnOnce() + Send + 'static) {
    queue.exec_async(move || {
        if catch_unwind(AssertUnwindSafe(work)).is_err() {
            log::error("work on the main thread panicked");
        }
    });
}

/// Runs `work` on the main thread and waits for its result. Fails instead of hanging when the
/// main thread stays busy for five seconds; the work is then skipped if it has not begun. Work that
/// has begun still finishes, and its result is dropped, on either thread. So a result that stands
/// for a change must undo it when dropped, or the caller must undo it after an error.
pub fn call<R: Send + 'static>(work: impl FnOnce() -> R + Send + 'static) -> Result<R> {
    if is_main() {
        return Ok(work());
    }
    call_on(DispatchQueue::main(), CALL_TIMEOUT, work)
}

fn call_on<R: Send + 'static>(
    queue: &DispatchQueue,
    timeout: Duration,
    work: impl FnOnce() -> R + Send + 'static,
) -> Result<R> {
    let (tx, rx) = mpsc::channel();
    let abandoned = Arc::new(AtomicBool::new(false));
    let skip = abandoned.clone();
    run_on(queue, move || {
        if !skip.load(Ordering::Acquire) {
            let _ = tx.send(work());
        }
    });
    rx.recv_timeout(timeout).map_err(|error| {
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

#[cfg(test)]
mod tests {
    use super::*;
    use dispatch2::DispatchQueueAttr;

    struct Undo(mpsc::Sender<()>);

    impl Drop for Undo {
        fn drop(&mut self) {
            let _ = self.0.send(());
        }
    }

    #[test]
    fn a_result_after_the_wait_is_dropped() {
        let queue = DispatchQueue::new("nitfix-late", DispatchQueueAttr::SERIAL);
        let (undo, undone) = mpsc::channel();
        let (finish, held) = mpsc::channel::<()>();
        let (begin, begun) = mpsc::channel();
        let result = call_on(&queue, Duration::from_secs(2), move || {
            let _ = begin.send(());
            let _ = held.recv();
            Undo(undo)
        });
        assert!(result.is_err() && begun.try_recv().is_ok());
        assert_eq!(undone.try_recv(), Err(mpsc::TryRecvError::Empty));
        assert!(finish.send(()).is_ok());
        assert_eq!(undone.recv_timeout(CALL_TIMEOUT), Ok(()));
    }

    #[test]
    fn work_that_did_not_begin_in_time_is_skipped() {
        let queue = DispatchQueue::new("nitfix-skipped", DispatchQueueAttr::SERIAL);
        let (finish, held) = mpsc::channel::<()>();
        run_on(&queue, move || {
            let _ = held.recv();
        });
        let ran = Arc::new(AtomicBool::new(false));
        let mark = ran.clone();
        assert!(call_on(&queue, Duration::from_millis(50), move || mark.store(true, Ordering::Release)).is_err());
        assert!(finish.send(()).is_ok());
        queue.exec_sync(|| {});
        assert!(!ran.load(Ordering::Acquire));
    }
}
