//! Sources of core `Signal`s, and watching a folder. Every guard stops when dropped.

use crate::{apps, main_thread::AssertSend};
use anyhow::{Context, Result, bail};
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use nitfix_core::Signal;
use objc2::{Message, rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::{
    NSRunningApplication, NSWorkspace, NSWorkspaceApplicationKey, NSWorkspaceDidActivateApplicationNotification,
    NSWorkspaceDidHideApplicationNotification, NSWorkspaceDidLaunchApplicationNotification,
    NSWorkspaceDidTerminateApplicationNotification, NSWorkspaceDidWakeNotification,
};
use objc2_core_foundation::{CFArray, CFString};
use objc2_core_services::{
    ConstFSEventStreamRef, FSEventStreamContext, FSEventStreamCreate, FSEventStreamEventFlags, FSEventStreamEventId,
    FSEventStreamInvalidate, FSEventStreamRef, FSEventStreamRelease, FSEventStreamSetDispatchQueue, FSEventStreamStart,
    FSEventStreamStop, kFSEventStreamCreateFlagFileEvents, kFSEventStreamCreateFlagNoDefer,
    kFSEventStreamEventIdSinceNow,
};
use objc2_foundation::{
    NSDistributedNotificationCenter, NSNotification, NSNotificationCenter, NSNotificationName, NSObjectProtocol,
    NSString,
};
use std::{
    ffi::{CStr, OsStr, c_char, c_void},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr::{self, NonNull},
    sync::Arc,
};

type Sink = Arc<dyn Fn(Signal) + Send + Sync>;
type AppEvent = (&'static NSNotificationName, fn(String, i32) -> Signal);
type Token = Retained<ProtocolObject<dyn NSObjectProtocol>>;

/// App, wake and unlock notifications.
pub struct Workspace {
    tokens: AssertSend<Vec<(Retained<NSNotificationCenter>, Token)>>,
}

/// `sink` runs on the main thread and must only hand the signal on.
pub fn watch_workspace(sink: impl Fn(Signal) + Send + Sync + 'static) -> Workspace {
    let sink: Sink = Arc::new(sink);
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    let mut tokens = Vec::new();
    // SAFETY: Constants that AppKit sets before our code runs and never changes.
    let app_events: [AppEvent; 4] = unsafe {
        [
            (NSWorkspaceDidLaunchApplicationNotification, |bundle, pid| Signal::AppLaunched { bundle, pid }),
            (NSWorkspaceDidActivateApplicationNotification, |bundle, pid| Signal::AppActivated { bundle, pid }),
            (NSWorkspaceDidHideApplicationNotification, |bundle, pid| Signal::AppHidden { bundle, pid }),
            (NSWorkspaceDidTerminateApplicationNotification, |bundle, pid| Signal::AppTerminated { bundle, pid }),
        ]
    };
    for (name, build) in app_events {
        observe(&mut tokens, &center, name, &sink, move |notification| {
            // SAFETY: A constant that AppKit sets before our code runs and never changes.
            let app =
                info(notification, unsafe { NSWorkspaceApplicationKey })?.downcast::<NSRunningApplication>().ok()?;
            let app = apps::describe(&app);
            Some(build(app.bundle, app.pid))
        });
    }
    // SAFETY: A constant that AppKit sets before our code runs and never changes.
    unsafe {
        observe(&mut tokens, &center, NSWorkspaceDidWakeNotification, &sink, |_| Some(Signal::DidWake));
    }
    let distributed = NSDistributedNotificationCenter::defaultCenter().into_super();
    observe(&mut tokens, &distributed, &NSString::from_str("com.apple.screenIsUnlocked"), &sink, |_| {
        Some(Signal::ScreenUnlocked)
    });
    // SAFETY: Notification centers accept removal from any thread, which is all that `Drop` does. The
    // blocks that the tokens may free there capture only `Send` values, see `observe`.
    Workspace { tokens: unsafe { AssertSend::new(tokens) } }
}

fn info(notification: &NSNotification, key: &NSString) -> Option<Retained<objc2::runtime::AnyObject>> {
    notification.userInfo()?.objectForKey(key)
}

fn observe(
    tokens: &mut Vec<(Retained<NSNotificationCenter>, Token)>,
    center: &NSNotificationCenter,
    name: &NSNotificationName,
    sink: &Sink,
    read: impl Fn(&NSNotification) -> Option<Signal> + Send + Sync + 'static,
) {
    let sink = sink.clone();
    let block = RcBlock::new(move |notification: NonNull<NSNotification>| {
        // SAFETY: The center passes a notification that it keeps alive until the block returns.
        if let Some(signal) = read(unsafe { notification.as_ref() }) {
            sink(signal);
        }
    });
    // SAFETY: `sink` and `read` are `Send`, `Sync` and `'static`, so the block may run on any thread
    // and for as long as the center keeps its copy. It takes the one argument the center passes.
    // Without a queue there is no other thread to agree with.
    let token = unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block) };
    tokens.push((center.retain(), token));
}

impl Drop for Workspace {
    fn drop(&mut self) {
        for (center, token) in self.tokens.get() {
            // SAFETY: The token is what this center returned for the observer, and we still own it.
            unsafe { center.removeObserver((**token).as_ref()) };
        }
    }
}

struct WatchContext {
    /// What the caller asked for, and the real folder the system reports paths under.
    dir: PathBuf,
    real: PathBuf,
    sink: Box<dyn Fn(PathBuf) + Send>,
}

/// Reports changes anywhere under one folder.
pub struct FolderWatch {
    stream: FSEventStreamRef,
    queue: DispatchRetained<DispatchQueue>,
    context: *mut WatchContext,
    started: bool,
}

// SAFETY: The stream belongs to its dispatch queue and not to a thread. After `watch_folder` only
// `Drop` uses the pointers, with sole access. The context holds only `Send` values, and until it is
// freed only the serial queue reads it, one callback at a time.
unsafe impl Send for FolderWatch {}

/// `sink` runs on a private queue. One change can be reported more than once.
pub fn watch_folder(dir: &Path, sink: impl Fn(PathBuf) + Send + 'static) -> Result<FolderWatch> {
    let real = dir.canonicalize().with_context(|| format!("{} cannot be watched", dir.display()))?;
    let path = CFString::from_str(&real.to_string_lossy());
    let context = Box::into_raw(Box::new(WatchContext { dir: dir.to_owned(), real, sink: Box::new(sink) }));
    let mut stream_context =
        FSEventStreamContext { version: 0, info: context.cast(), retain: None, release: None, copyDescription: None };
    let queue = DispatchQueue::new("io.github.itsthangtran.nitfix.folder", None);
    // SAFETY: The paths are an array of strings, and it and `stream_context` are only read during the
    // call. `on_paths` casts `info` back to the `WatchContext` it is here, which outlives the stream.
    // Without `kFSEventStreamCreateFlagUseCFTypes` it gets the C strings it expects.
    let stream = unsafe {
        FSEventStreamCreate(
            None,
            Some(on_paths),
            &mut stream_context,
            CFArray::from_objects(&[&*path]).as_opaque(),
            kFSEventStreamEventIdSinceNow,
            0.2,
            kFSEventStreamCreateFlagFileEvents | kFSEventStreamCreateFlagNoDefer,
        )
    };
    if stream.is_null() {
        // SAFETY: From `Box::into_raw` above, and there is no stream that could pass it on.
        drop(unsafe { Box::from_raw(context) });
        bail!("{} cannot be watched", dir.display());
    }
    let mut watch = FolderWatch { stream, queue, context, started: false };
    // SAFETY: The stream is not null and `watch` releases it only when dropped. `watch` keeps the
    // queue for as long.
    unsafe { FSEventStreamSetDispatchQueue(stream, Some(&watch.queue)) };
    // SAFETY: The same live stream, which has its queue, as a start requires.
    watch.started = unsafe { FSEventStreamStart(stream) };
    if !watch.started {
        bail!("{} cannot be watched", dir.display());
    }
    Ok(watch)
}

impl Drop for FolderWatch {
    fn drop(&mut self) {
        // SAFETY: We own the one reference from `FSEventStreamCreate` and give it up last. The stream
        // has had a queue since `watch_folder`, as invalidating requires.
        unsafe {
            // FSEvents allows a stop only after a successful start.
            if self.started {
                FSEventStreamStop(self.stream);
            }
            FSEventStreamInvalidate(self.stream);
            FSEventStreamRelease(self.stream);
        }
        // SAFETY: The context holds only `Send` values, and from here only the queue uses it.
        let context = unsafe { AssertSend::new(self.context) };
        // A callback may still be running, so free its context behind it on the same queue.
        // SAFETY: From `Box::into_raw` in `watch_folder`, and freed only here. The invalidated stream
        // queues no more callbacks, and on a serial queue the earlier ones have returned by then.
        self.queue.exec_async(move || drop(unsafe { Box::from_raw(context.into_inner()) }));
    }
}

unsafe extern "C-unwind" fn on_paths(
    _stream: ConstFSEventStreamRef,
    context: *mut c_void,
    count: usize,
    paths: NonNull<c_void>,
    _flags: NonNull<FSEventStreamEventFlags>,
    _ids: NonNull<FSEventStreamEventId>,
) {
    // SAFETY: `watch_folder` passed a `WatchContext`, which `Drop` frees on this queue behind the last
    // callback. Only shared references to it are ever made.
    let context = unsafe { &*context.cast::<WatchContext>() };
    // SAFETY: Without `kFSEventStreamCreateFlagUseCFTypes` this is a C array of `count` strings that
    // FSEvents owns until the callback returns.
    let paths = unsafe { std::slice::from_raw_parts(paths.cast::<*const c_char>().as_ptr(), count) };
    for path in paths.iter().filter(|path| !ptr::eq(**path, ptr::null())) {
        // SAFETY: Not null, checked above, and one of the C strings that live until we return.
        let path = Path::new(OsStr::from_bytes(unsafe { CStr::from_ptr(*path) }.to_bytes()));
        (context.sink)(match path.strip_prefix(&context.real) {
            Ok(rest) if rest.as_os_str().is_empty() => context.dir.clone(),
            Ok(rest) => context.dir.join(rest),
            Err(_) => path.to_owned(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};

    #[test]
    fn folder_changes_use_the_path_the_caller_gave() -> Result<()> {
        // /tmp is a link to /private/tmp, which is what the system reports.
        let dir = PathBuf::from(format!("/tmp/nitfix-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let (tx, rx) = mpsc::channel();
        let watch = watch_folder(&dir, move |path| {
            let _ = tx.send(path);
        })?;
        let file = dir.join("new.txt");
        std::fs::write(&file, "x")?;
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let mut seen = false;
        while !seen && std::time::Instant::now() < deadline {
            seen = rx.recv_timeout(Duration::from_secs(1)).is_ok_and(|path| path == file);
        }
        drop(watch);
        std::fs::remove_dir_all(&dir)?;
        assert!(seen);
        Ok(())
    }
}
