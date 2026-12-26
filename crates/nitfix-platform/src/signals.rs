//! Sources of core `Signal`s. The engine owns one of each; every guard stops when dropped.

use crate::{apps, main_thread::AssertSend};
use block2::RcBlock;
use nitfix_core::Signal;
use objc2::{Message, rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::{
    NSRunningApplication, NSWorkspace, NSWorkspaceApplicationKey, NSWorkspaceDidActivateApplicationNotification,
    NSWorkspaceDidDeactivateApplicationNotification, NSWorkspaceDidHideApplicationNotification,
    NSWorkspaceDidLaunchApplicationNotification, NSWorkspaceDidTerminateApplicationNotification,
    NSWorkspaceDidWakeNotification,
};
use objc2_foundation::{
    NSDistributedNotificationCenter, NSNotification, NSNotificationCenter, NSNotificationName, NSObjectProtocol,
    NSString,
};
use std::{ptr::NonNull, sync::Arc};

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
        observe(&mut tokens, &center, NSWorkspaceDidWakeNotification, &sink, |_| Some(Signal::DidWake));
    }
    let distributed = NSDistributedNotificationCenter::defaultCenter().into_super();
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
