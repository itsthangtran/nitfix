//! Sources of core `Signal`s. The engine owns one of each; every guard stops when dropped.

use crate::{apps, main_thread::AssertSend, pasteboard};
use anyhow::{Context, Result, bail};
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use nitfix_core::Signal;
use objc2::{Message, rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::{
    NSRunningApplication, NSWorkspace, NSWorkspaceApplicationKey, NSWorkspaceDidActivateApplicationNotification,
    NSWorkspaceDidDeactivateApplicationNotification, NSWorkspaceDidHideApplicationNotification,
    NSWorkspaceDidLaunchApplicationNotification, NSWorkspaceDidMountNotification,
    NSWorkspaceDidTerminateApplicationNotification, NSWorkspaceDidWakeNotification, NSWorkspaceVolumeURLKey,
    NSWorkspaceWillSleepNotification,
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
    NSString, NSURL,
};
use std::{
    ffi::{CStr, OsStr, c_char, c_void},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr::{self, NonNull},
    sync::{Arc, mpsc},
    thread::JoinHandle,
    time::Duration,
};

const PASTEBOARD_INTERVAL: Duration = Duration::from_millis(500);

type Sink = Arc<dyn Fn(Signal) + Send + Sync>;
type AppEvent = (&'static NSNotificationName, fn(String, i32) -> Signal);
type Token = Retained<ProtocolObject<dyn NSObjectProtocol>>;

/// App, volume, sleep and lock notifications.
pub struct Workspace {
    tokens: AssertSend<Vec<(Retained<NSNotificationCenter>, Token)>>,
}

/// `sink` runs on the main thread and must only hand the signal on.
pub fn watch_workspace(sink: impl Fn(Signal) + Send + Sync + 'static) -> Workspace {
    let sink: Sink = Arc::new(sink);
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    let mut tokens = Vec::new();
    let app_events: [AppEvent; 5] = unsafe {
        [
            (NSWorkspaceDidLaunchApplicationNotification, |bundle, pid| Signal::AppLaunched { bundle, pid }),
            (NSWorkspaceDidActivateApplicationNotification, |bundle, pid| Signal::AppActivated { bundle, pid }),
            (NSWorkspaceDidDeactivateApplicationNotification, |bundle, pid| Signal::AppDeactivated { bundle, pid }),
            (NSWorkspaceDidHideApplicationNotification, |bundle, pid| Signal::AppHidden { bundle, pid }),
            (NSWorkspaceDidTerminateApplicationNotification, |bundle, pid| Signal::AppTerminated { bundle, pid }),
        ]
    };
    for (name, build) in app_events {
        observe(&mut tokens, &center, name, &sink, move |notification| {
            let app =
                info(notification, unsafe { NSWorkspaceApplicationKey })?.downcast::<NSRunningApplication>().ok()?;
            let app = apps::describe(&app);
            Some(build(app.bundle, app.pid))
        });
    }
    unsafe {
        observe(&mut tokens, &center, NSWorkspaceDidMountNotification, &sink, |notification| {
            let url = info(notification, NSWorkspaceVolumeURLKey)?.downcast::<NSURL>().ok()?;
            Some(Signal::VolumeMounted { path: url.to_file_path()? })
        });
        observe(&mut tokens, &center, NSWorkspaceWillSleepNotification, &sink, |_| Some(Signal::WillSleep));
        observe(&mut tokens, &center, NSWorkspaceDidWakeNotification, &sink, |_| Some(Signal::DidWake));
    }
    let distributed = NSDistributedNotificationCenter::defaultCenter().into_super();
    observe(&mut tokens, &distributed, &NSString::from_str("com.apple.screenIsLocked"), &sink, |_| {
        Some(Signal::ScreenLocked)
    });
    observe(&mut tokens, &distributed, &NSString::from_str("com.apple.screenIsUnlocked"), &sink, |_| {
        Some(Signal::ScreenUnlocked)
    });
    // Notification centers accept removal from any thread.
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
    read: impl Fn(&NSNotification) -> Option<Signal> + 'static,
) {
    let sink = sink.clone();
    let block = RcBlock::new(move |notification: NonNull<NSNotification>| {
        if let Some(signal) = read(unsafe { notification.as_ref() }) {
            sink(signal);
        }
    });
    let token = unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block) };
    tokens.push((center.retain(), token));
}

impl Drop for Workspace {
    fn drop(&mut self) {
        for (center, token) in self.tokens.get() {
            unsafe { center.removeObserver((**token).as_ref()) };
        }
    }
}

/// Polls the clipboard change count twice a second, so keep it only while something needs it.
pub struct PasteboardWatch {
    stop: Option<mpsc::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

/// `sink` runs on the polling thread.
pub fn watch_pasteboard(sink: impl Fn(Signal) + Send + 'static) -> Result<PasteboardWatch> {
    let (stop, stopped) = mpsc::channel::<()>();
    let mut last = pasteboard::change_count();
    let thread = std::thread::Builder::new().name("nitfix-pasteboard".into()).spawn(move || {
        while stopped.recv_timeout(PASTEBOARD_INTERVAL) == Err(mpsc::RecvTimeoutError::Timeout) {
            let count = pasteboard::change_count();
            if count != last {
                last = count;
                sink(Signal::PasteboardChanged { count });
            }
        }
    })?;
    Ok(PasteboardWatch { stop: Some(stop), thread: Some(thread) })
}

impl Drop for PasteboardWatch {
    fn drop(&mut self) {
        self.stop.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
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
}

// The stream is driven by its own serial queue and FSEvents calls are thread safe.
unsafe impl Send for FolderWatch {}

/// `sink` runs on a private queue. One change can be reported more than once.
pub fn watch_folder(dir: &Path, sink: impl Fn(PathBuf) + Send + 'static) -> Result<FolderWatch> {
    let real = dir.canonicalize().with_context(|| format!("{} cannot be watched", dir.display()))?;
    let path = CFString::from_str(&real.to_string_lossy());
    let context = Box::into_raw(Box::new(WatchContext { dir: dir.to_owned(), real, sink: Box::new(sink) }));
    let mut stream_context =
        FSEventStreamContext { version: 0, info: context.cast(), retain: None, release: None, copyDescription: None };
    let queue = DispatchQueue::new("io.github.itsthangtran.nitfix.folder", None);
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
        drop(unsafe { Box::from_raw(context) });
        bail!("{} cannot be watched", dir.display());
    }
    let watch = FolderWatch { stream, queue, context };
    unsafe { FSEventStreamSetDispatchQueue(stream, Some(&watch.queue)) };
    if !unsafe { FSEventStreamStart(stream) } {
        bail!("{} cannot be watched", dir.display());
    }
    Ok(watch)
}

impl Drop for FolderWatch {
    fn drop(&mut self) {
        unsafe {
            FSEventStreamStop(self.stream);
            FSEventStreamInvalidate(self.stream);
            FSEventStreamRelease(self.stream);
        }
        // A callback may still be running, so free its context behind it on the same queue.
        let context = unsafe { AssertSend::new(self.context) };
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
    let context = unsafe { &*context.cast::<WatchContext>() };
    let paths = unsafe { std::slice::from_raw_parts(paths.cast::<*const c_char>().as_ptr(), count) };
    for path in paths.iter().filter(|path| !ptr::eq(**path, ptr::null())) {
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
