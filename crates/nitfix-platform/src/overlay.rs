//! The timer that shows while Command+Q is held.

use crate::main_thread;
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSFont, NSPanel, NSPopUpMenuWindowLevel, NSScreen, NSTextAlignment, NSTextField,
    NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
    NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSNumber, NSString};
use objc2_quartz_core::{CABasicAnimation, CALayer, CAMediaTiming};
use std::{cell::RefCell, time::Duration};

thread_local! {
    /// Only the main thread fills this.
    static HOLD: RefCell<Option<Retained<NSPanel>>> = const { RefCell::new(None) };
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

        let back = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(main), rect(0.0, 0.0, width, height));
        back.setMaterial(NSVisualEffectMaterial::HUDWindow);
        back.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        back.setState(NSVisualEffectState::Active);
        back.setWantsLayer(true);
        if let Some(layer) = back.layer() {
            layer.setCornerRadius(18.0);
            layer.setMasksToBounds(true);
        }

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
    if let Some(panel) = HOLD.take() {
        panel.orderOut(None);
        panel.close();
    }
}
