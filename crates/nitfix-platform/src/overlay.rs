//! Panels above all apps: the timer while Command+Q is held, and the cover while input is locked.

use crate::main_thread;
use anyhow::{Result, anyhow};
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSFont, NSPanel, NSPopUpMenuWindowLevel, NSScreen, NSTextAlignment, NSTextField,
    NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
    NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGShieldingWindowLevel;
use objc2_foundation::{NSNumber, NSString};
use objc2_quartz_core::{CABasicAnimation, CALayer, CAMediaTiming};
use std::{
    cell::RefCell,
    sync::mpsc::{self, Receiver},
    time::Duration,
};

thread_local! {
    /// Only the main thread fills these.
    static HOLD: RefCell<Option<Retained<NSPanel>>> = const { RefCell::new(None) };
    static COVER: RefCell<Vec<Retained<NSPanel>>> = const { RefCell::new(Vec::new()) };
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> CGRect {
    CGRect { origin: CGPoint { x, y }, size: CGSize { width, height } }
}

/// A click-through panel above everything on every Space.
fn panel(main: MainThreadMarker, frame: CGRect) -> Retained<NSPanel> {
    let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(main),
        frame,
        style,
        NSBackingStoreType::Buffered,
        false,
    );
    // SAFETY: False is the sound value: `Retained` gives up our reference, and a panel that also
    // released itself on close would give it up a second time.
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setLevel(NSPopUpMenuWindowLevel);
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setIgnoresMouseEvents(true);
    panel.setHidesOnDeactivate(false);
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    panel
}

/// The rounded glass background of a small panel.
fn glass(main: MainThreadMarker, width: f64, height: f64) -> Retained<NSVisualEffectView> {
    let back = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(main), rect(0.0, 0.0, width, height));
    back.setMaterial(NSVisualEffectMaterial::HUDWindow);
    back.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    back.setState(NSVisualEffectState::Active);
    back.setWantsLayer(true);
    if let Some(layer) = back.layer() {
        layer.setCornerRadius(18.0);
        layer.setMasksToBounds(true);
    }
    back
}

/// Shows a message with a bar that fills over `duration`. Replaces the previous one.
pub fn show_hold(message: String, duration: Duration) {
    main_thread::run(move || {
        let Some(main) = MainThreadMarker::new() else { return };
        close_hold();
        let Some(screen) = NSScreen::mainScreen(main) else { return };
        let area = screen.visibleFrame();
        let (width, height) = (300.0, 76.0);
        let x = area.origin.x + (area.size.width - width) / 2.0;
        let y = area.origin.y + (area.size.height - height) / 2.0;
        let panel = panel(main, rect(x, y, width, height));
        panel.setHasShadow(true);

        let back = glass(main, width, height);

        let label = NSTextField::labelWithString(&NSString::from_str(&message), main);
        label.setFont(Some(&NSFont::systemFontOfSize(14.0)));
        label.setAlignment(NSTextAlignment::Center);
        label.setFrame(rect(12.0, 36.0, width - 24.0, 22.0));
        back.addSubview(&label);

        let track = NSView::initWithFrame(NSView::alloc(main), rect(24.0, 20.0, width - 48.0, 6.0));
        track.setWantsLayer(true);
        if let Some(layer) = track.layer() {
            layer.setCornerRadius(3.0);
            layer.setMasksToBounds(true);
            layer.setBackgroundColor(Some(&NSColor::tertiaryLabelColor().CGColor()));
            let bar = CALayer::layer();
            bar.setAnchorPoint(CGPoint { x: 0.0, y: 0.0 });
            bar.setFrame(rect(0.0, 0.0, width - 48.0, 6.0));
            bar.setBackgroundColor(Some(&NSColor::controlAccentColor().CGColor()));
            layer.addSublayer(&bar);
            let key = NSString::from_str("transform.scale.x");
            let animation = CABasicAnimation::animationWithKeyPath(Some(&key));
            // SAFETY: The animated `transform.scale.x` is a number, and so is this. It is retained.
            unsafe { animation.setFromValue(Some(&NSNumber::new_f64(0.0))) };
            animation.setDuration(duration.as_secs_f64());
            bar.addAnimation_forKey(&animation, Some(&key));
        }
        back.addSubview(&track);
        panel.setContentView(Some(&back));
        panel.orderFrontRegardless();
        HOLD.set(Some(panel));
    });
}

pub fn hide_hold() {
    main_thread::run(close_hold);
}

fn close_hold() {
    HOLD.take().iter().for_each(close);
}

fn close(panel: &Retained<NSPanel>) {
    panel.orderOut(None);
    panel.close();
}

/// Covers every display in black with `text` in the middle, or shows only `text` at the top of the
/// main one. Fails unless it is on the screen.
pub(crate) fn show_cover(text: String, black: bool) -> Result<()> {
    match main_thread::call(move || open_cover(&text, black)) {
        Ok(true) => Ok(()),
        Ok(false) => Err(anyhow!("No display to show the way out on")),
        Err(error) => {
            // It may still open after the wait for it ended.
            close_cover();
            Err(error)
        }
    }
}

/// Fits the open cover to the displays there are now.
pub(crate) fn move_cover(text: String, black: bool) {
    main_thread::run(move || {
        open_cover(&text, black);
    });
}

/// Answers once the cover is gone.
pub(crate) fn close_cover() -> Receiver<()> {
    let (tx, rx) = mpsc::channel();
    main_thread::run(move || {
        COVER.take().iter().for_each(close);
        let _ = tx.send(());
    });
    rx
}

fn open_cover(text: &str, black: bool) -> bool {
    let Some(main) = MainThreadMarker::new() else { return false };
    let screens = NSScreen::screens(main);
    let panels: Vec<_> = if black {
        screens.iter().map(|screen| cover(main, screen.frame(), text, true)).collect()
    } else {
        let (width, height) = (400.0, 48.0);
        let top = |area: CGRect| {
            let x = area.origin.x + (area.size.width - width) / 2.0;
            rect(x, area.origin.y + area.size.height - height - 12.0, width, height)
        };
        screens.iter().take(1).map(|screen| cover(main, top(screen.visibleFrame()), text, false)).collect()
    };
    let shown = !panels.is_empty();
    // The old ones go last, so nothing shows through.
    COVER.replace(panels).iter().for_each(close);
    shown
}

fn cover(main: MainThreadMarker, frame: CGRect, text: &str, black: bool) -> Retained<NSPanel> {
    let panel = panel(main, frame);
    panel.setLevel(CGShieldingWindowLevel() as isize);
    let CGSize { width, height } = frame.size;
    let content = if black {
        panel.setOpaque(true);
        panel.setBackgroundColor(Some(&NSColor::blackColor()));
        NSView::initWithFrame(NSView::alloc(main), rect(0.0, 0.0, width, height))
    } else {
        Retained::into_super(glass(main, width, height))
    };
    let label = NSTextField::labelWithString(&NSString::from_str(text), main);
    label.setAlignment(NSTextAlignment::Center);
    label.setFont(Some(&NSFont::systemFontOfSize(if black { 17.0 } else { 14.0 })));
    if black {
        label.setTextColor(Some(&NSColor::colorWithWhite_alpha(1.0, 0.7)));
    }
    let line = label.fittingSize().height;
    label.setFrame(rect(0.0, (height - line) / 2.0, width, line));
    content.addSubview(&label);
    panel.setContentView(Some(&content));
    // A new window may be moved off a display that is not the main one.
    panel.setFrame_display(frame, true);
    panel.orderFrontRegardless();
    panel
}
