//! A short message on the screen that says what just happened.

use crate::{log, main_thread};
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSEvent, NSFont, NSGlassEffectView, NSImage, NSImageScaling, NSImageView, NSPanel,
    NSScreen, NSTextAlignment, NSTextField, NSView, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use std::{
    cell::{Cell, RefCell},
    time::Duration,
};

const STATUS: isize = 25;
const HUD_HEIGHT: f64 = 56.0;
const HUD_TIME: Duration = Duration::from_millis(1400);

struct Hud {
    window: Retained<NSPanel>,
    icon: Retained<NSImageView>,
    label: Retained<NSTextField>,
}

thread_local! {
    static HUD: RefCell<Option<Hud>> = const { RefCell::new(None) };
    static HUD_TURN: Cell<u64> = const { Cell::new(0) };
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}

fn on_main(work: impl FnOnce(MainThreadMarker) + Send + 'static) {
    main_thread::run(move || {
        if let Some(main) = MainThreadMarker::new() {
            work(main);
        }
    });
}

fn symbol(name: &str) -> Option<Retained<NSImage>> {
    NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(name), None)
}

fn screen_at(point: NSPoint, main: MainThreadMarker) -> Option<Retained<NSScreen>> {
    let screens = NSScreen::screens(main);
    let inside = |frame: NSRect| {
        point.x >= frame.origin.x
            && point.x < frame.origin.x + frame.size.width
            && point.y >= frame.origin.y
            && point.y <= frame.origin.y + frame.size.height
    };
    screens.iter().find(|screen| inside(screen.frame())).or_else(|| screens.firstObject())
}

/// Shows a short message near the bottom of the screen with the pointer, then fades it away by
/// itself. `icon` is an SF Symbol.
pub fn show_message(icon: &str, message: &str) {
    let (icon, message) = (icon.to_owned(), message.to_owned());
    on_main(move |main| {
        let turn = HUD_TURN.get() + 1;
        HUD_TURN.set(turn);
        HUD.with_borrow_mut(|slot| {
            let hud = slot.get_or_insert_with(|| hud(main));
            hud.icon.setImage(symbol(&icon).as_deref());
            hud.label.setStringValue(&NSString::from_str(&message));
            hud.label.sizeToFit();
            let text = hud.label.frame().size;
            let text_width = text.width.min(420.0);
            hud.label.setFrame(rect(52.0, (HUD_HEIGHT - text.height) / 2.0, text_width, text.height));
            let width = 52.0 + text_width + 20.0;
            if let Some(screen) = screen_at(NSEvent::mouseLocation(), main) {
                let room = screen.visibleFrame();
                let x = room.origin.x + (room.size.width - width) / 2.0;
                hud.window.setFrame_display(rect(x, room.origin.y + 90.0, width, HUD_HEIGHT), true);
            }
            hud.window.orderFrontRegardless();
        });
        let hide = std::thread::Builder::new().name("nitfix-message".into()).spawn(move || {
            std::thread::sleep(HUD_TIME);
            on_main(move |_| {
                if HUD_TURN.get() == turn {
                    HUD.with_borrow(|hud| {
                        if let Some(hud) = hud {
                            hud.window.orderOut(None);
                        }
                    });
                }
            });
        });
        if let Err(error) = hide {
            log::error(format_args!("message timer failed: {error}"));
        }
    });
}

fn hud(main: MainThreadMarker) -> Hud {
    let frame = rect(0.0, 0.0, 240.0, HUD_HEIGHT);
    let window = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(main),
        frame,
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        true,
    );
    // SAFETY: False is the sound value: `Retained` gives up our reference, and a panel that also
    // released itself on close would give it up a second time.
    unsafe { window.setReleasedWhenClosed(false) };
    window.setLevel(STATUS);
    window.setHidesOnDeactivate(false);
    window.setIgnoresMouseEvents(true);
    window.setOpaque(false);
    window.setBackgroundColor(Some(&NSColor::clearColor()));
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary,
    );
    let glass = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(main), frame);
    glass.setCornerRadius(HUD_HEIGHT / 2.0);
    let content = NSView::initWithFrame(NSView::alloc(main), frame);
    let icon = NSImageView::initWithFrame(NSImageView::alloc(main), rect(18.0, (HUD_HEIGHT - 24.0) / 2.0, 24.0, 24.0));
    icon.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
    icon.setContentTintColor(Some(&NSColor::labelColor()));
    let label = NSTextField::labelWithString(&NSString::new(), main);
    label.setFont(Some(&NSFont::systemFontOfSize(15.0)));
    label.setAlignment(NSTextAlignment::Left);
    content.addSubview(&icon);
    content.addSubview(&label);
    glass.setContentView(Some(&content));
    window.setContentView(Some(&glass));
    Hud { window, icon, label }
}
