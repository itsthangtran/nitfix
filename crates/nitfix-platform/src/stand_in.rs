//! Makes this app the active one for a while. macOS keeps one app with a Dock icon visible, so
//! hiding the last one only works while this app takes its place.

use crate::{apps, log, main_thread, panels};
use anyhow::{Result, bail};
use block2::RcBlock;
use objc2::{
    MainThreadMarker, MainThreadOnly,
    rc::Retained,
    runtime::{NSObjectProtocol, ProtocolObject},
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDidResignActiveNotification, NSBackingStoreType,
    NSWindow, NSWindowStyleMask,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSNotification, NSNotificationCenter};
use std::{cell::RefCell, ptr::NonNull, time::Duration};

struct Stay {
    /// macOS only activates an app with a Dock icon when it has a window.
    window: Retained<NSWindow>,
    before: NSApplicationActivationPolicy,
    observer: Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
}

thread_local! {
    /// Only the main thread fills this.
    static STAY: RefCell<Option<Stay>> = const { RefCell::new(None) };
}

/// Takes over and stays, with a Dock icon, until another app becomes active. Call it from a worker
/// thread.
pub fn begin() -> Result<()> {
    main_thread::run(|| {
        let Some(main) = MainThreadMarker::new() else { return };
        let app = NSApplication::sharedApplication(main);
        if STAY.with_borrow(Option::is_none) {
            let window = invisible_window(main);
            let before = app.activationPolicy();
            window.makeKeyAndOrderFront(None);
            app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
            STAY.set(Some(Stay { window, before, observer: None }));
        }
    });
    let own = std::process::id() as i32;
    for _ in 0..20 {
        // The change of policy needs a moment before macOS accepts the activation.
        std::thread::sleep(Duration::from_millis(75));
        if apps::frontmost().is_some_and(|app| app.pid == own) {
            main_thread::run(leave_with_focus);
            return Ok(());
        }
        main_thread::run(panels::come_forward);
    }
    main_thread::run(end);
    bail!("Nitfix could not become the active app")
}

fn invisible_window(main: MainThreadMarker) -> Retained<NSWindow> {
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(main),
            CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: 2.0, height: 2.0 } },
            NSWindowStyleMask::Titled,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    unsafe { window.setReleasedWhenClosed(false) };
    window.setAlphaValue(0.01);
    window.setIgnoresMouseEvents(true);
    window
}

/// Goes back once another app becomes active.
fn leave_with_focus() {
    let Some(main) = MainThreadMarker::new() else { return };
    if !NSApplication::sharedApplication(main).isActive() {
        return end();
    }
    STAY.with_borrow_mut(|stay| {
        let Some(stay) = stay.as_mut().filter(|stay| stay.observer.is_none()) else { return };
        let block = RcBlock::new(|_: NonNull<NSNotification>| main_thread::run(end));
        let center = NSNotificationCenter::defaultCenter();
        let name = unsafe { NSApplicationDidResignActiveNotification };
        stay.observer =
            Some(unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block) });
    });
}

fn end() {
    let Some(main) = MainThreadMarker::new() else { return };
    let Some(stay) = STAY.take() else { return };
    if let Some(observer) = &stay.observer {
        unsafe { NSNotificationCenter::defaultCenter().removeObserver((**observer).as_ref()) };
    }
    stay.window.orderOut(None);
    stay.window.close();
    if !NSApplication::sharedApplication(main).setActivationPolicy(stay.before) {
        log::error("the Dock icon stays until Nitfix opens again");
    }
}
