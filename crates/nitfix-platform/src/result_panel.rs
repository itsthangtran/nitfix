//! Small windows for results: a text panel under the menu bar icon, a short message on the
//! screen, and a menu bar icon that shows one state.

use crate::{log, main_thread, pasteboard};
use block2::RcBlock;
use objc2::{
    AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool, NSObject},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSAutoresizingMaskOptions, NSBackingStoreType, NSBezierPath, NSButton, NSColor, NSEvent, NSFont,
    NSImage, NSImageResizingMode, NSImageScaling, NSImageView, NSPanel, NSScreen, NSStatusBar, NSStatusItem,
    NSTextAlignment, NSTextField, NSTextView, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial,
    NSVisualEffectState, NSVisualEffectView, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};
use std::{
    cell::{Cell, RefCell},
    time::Duration,
};

const FLOATING: isize = 3;
const STATUS: isize = 25;
const TEXT_SIZE: NSSize = NSSize::new(380.0, 260.0);
const FOOTER: f64 = 48.0;
const MARGIN: f64 = 12.0;
const HUD_HEIGHT: f64 = 56.0;
const HUD_TIME: Duration = Duration::from_millis(1400);
/// `NSVariableStatusItemLength`.
const VARIABLE_LENGTH: f64 = -1.0;

type Action = Box<dyn Fn()>;

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "NitfixPanelTarget"]
    #[ivars = Action]
    struct Target;

    impl Target {
        #[unsafe(method(press:))]
        fn press(&self, _sender: *mut AnyObject) {
            (self.ivars())();
        }
    }
);

impl Target {
    fn new(action: impl Fn() + 'static) -> Retained<Self> {
        let target = Self::alloc().set_ivars(Box::new(action) as Action);
        unsafe { msg_send![super(target), init] }
    }
}

struct TextPanel {
    window: Retained<NSPanel>,
    text: Retained<NSTextView>,
    caption: Retained<NSTextField>,
    copy: Retained<NSButton>,
    _target: Retained<Target>,
}

struct Hud {
    window: Retained<NSPanel>,
    icon: Retained<NSImageView>,
    label: Retained<NSTextField>,
}

struct Icon {
    item: Retained<NSStatusItem>,
    _target: Retained<Target>,
}

thread_local! {
    static TEXT: RefCell<Option<TextPanel>> = const { RefCell::new(None) };
    static COPY: RefCell<String> = const { RefCell::new(String::new()) };
    static HUD: RefCell<Option<Hud>> = const { RefCell::new(None) };
    static HUD_TURN: Cell<u64> = const { Cell::new(0) };
    static ICON: RefCell<Option<Icon>> = const { RefCell::new(None) };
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

/// Shows `body` under this app's menu bar icon and replaces what the panel showed before. With
/// `can_copy` a button copies the text.
pub fn show_text(title: &str, body: &str, caption: &str, can_copy: bool) {
    let (title, body, caption) = (title.to_owned(), body.to_owned(), caption.to_owned());
    on_main(move |main| {
        TEXT.with_borrow_mut(|slot| {
            let panel = slot.get_or_insert_with(|| text_panel(main));
            panel.window.setTitle(&NSString::from_str(&title));
            panel.text.setString(&NSString::from_str(&body));
            panel.caption.setStringValue(&NSString::from_str(&caption));
            panel.copy.setTitle(&NSString::from_str("Copy translation"));
            panel.copy.setHidden(!can_copy);
            if !panel.window.isVisible() {
                place_under_icon(&panel.window, main);
            }
            panel.window.makeKeyAndOrderFront(None);
        });
        COPY.set(body);
    });
}

pub fn close_text() {
    on_main(|_| {
        TEXT.with_borrow(|panel| {
            if let Some(panel) = panel {
                panel.window.orderOut(None);
            }
        });
    });
}

fn text_panel(main: MainThreadMarker) -> TextPanel {
    let style = NSWindowStyleMask::Titled
        | NSWindowStyleMask::Closable
        | NSWindowStyleMask::Resizable
        | NSWindowStyleMask::UtilityWindow
        | NSWindowStyleMask::NonactivatingPanel;
    let (width, height) = (TEXT_SIZE.width, TEXT_SIZE.height);
    let window = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(main),
        rect(0.0, 0.0, width, height),
        style,
        NSBackingStoreType::Buffered,
        true,
    );
    unsafe { window.setReleasedWhenClosed(false) };
    window.setLevel(FLOATING);
    window.setHidesOnDeactivate(false);
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::MoveToActiveSpace | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );
    let content = NSView::initWithFrame(NSView::alloc(main), rect(0.0, 0.0, width, height));
    let grow = NSAutoresizingMaskOptions::ViewWidthSizable;
    let scroll = NSTextView::scrollableTextView(main);
    scroll.setFrame(rect(0.0, FOOTER, width, height - FOOTER));
    scroll.setAutoresizingMask(grow | NSAutoresizingMaskOptions::ViewHeightSizable);
    scroll.setDrawsBackground(false);
    let text = scroll
        .documentView()
        .and_then(|view| view.downcast::<NSTextView>().ok())
        .unwrap_or_else(|| NSTextView::new(main));
    text.setEditable(false);
    text.setDrawsBackground(false);
    text.setTextContainerInset(NSSize::new(MARGIN - 4.0, MARGIN));
    text.setFont(Some(&NSFont::systemFontOfSize(14.0)));
    text.setTextColor(Some(&NSColor::labelColor()));
    let target = Target::new(copy_text);
    let copy = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str("Copy translation"),
            Some(&target),
            Some(sel!(press:)),
            main,
        )
    };
    copy.sizeToFit();
    let button = copy.frame().size;
    copy.setFrameOrigin(NSPoint::new(width - button.width - MARGIN, (FOOTER - button.height) / 2.0));
    copy.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinXMargin);
    copy.setKeyEquivalent(&NSString::from_str("\r"));
    let caption = NSTextField::labelWithString(&NSString::new(), main);
    caption.setFrame(rect(MARGIN, (FOOTER - 17.0) / 2.0, width - button.width - 3.0 * MARGIN, 17.0));
    caption.setAutoresizingMask(grow);
    caption.setTextColor(Some(&NSColor::secondaryLabelColor()));
    for view in [&*scroll as &NSView, &copy, &caption] {
        content.addSubview(view);
    }
    window.setContentView(Some(&content));
    TextPanel { window, text, caption, copy, _target: target }
}

fn copy_text() {
    if let Err(error) = COPY.with_borrow(|text| pasteboard::set_text(text)) {
        log::error(format_args!("copying failed: {error}"));
        return;
    }
    TEXT.with_borrow(|panel| {
        if let Some(panel) = panel {
            panel.copy.setTitle(&NSString::from_str("Copied"));
        }
    });
}

/// The window AppKit makes for this app's own menu bar icon.
fn icon_frame(main: MainThreadMarker) -> Option<NSRect> {
    let own = ICON
        .with_borrow(|icon| icon.as_ref().and_then(|icon| icon.item.button(main)).and_then(|button| button.window()));
    NSApplication::sharedApplication(main)
        .windows()
        .iter()
        .filter(|window| own.as_ref().is_none_or(|own| own != window))
        .find(|window| window.class().name().to_string_lossy().contains("StatusBarWindow"))
        .map(|window| window.frame())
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

fn place_under_icon(window: &NSWindow, main: MainThreadMarker) {
    let icon = icon_frame(main);
    let point = icon.map_or_else(NSEvent::mouseLocation, |icon| icon.origin);
    let Some(screen) = screen_at(point, main) else { return };
    let (room, size) = (screen.visibleFrame(), window.frame().size);
    let right = room.origin.x + room.size.width - size.width - MARGIN;
    let x = icon.map_or(right, |icon| icon.origin.x + (icon.size.width - size.width) / 2.0);
    let top = room.origin.y + room.size.height - 6.0;
    window.setFrameOrigin(NSPoint::new(x.min(right).max(room.origin.x + MARGIN), top - size.height));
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

/// Cuts the blur behind the window too, which a corner radius does not.
fn pill() -> Retained<NSImage> {
    let radius = HUD_HEIGHT / 2.0;
    let draw = RcBlock::new(move |frame: NSRect| {
        NSColor::blackColor().set();
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(frame, radius, radius).fill();
        Bool::YES
    });
    let size = NSSize::new(HUD_HEIGHT + 1.0, HUD_HEIGHT);
    let image = NSImage::imageWithSize_flipped_drawingHandler(size, false, &draw);
    image.setCapInsets(NSEdgeInsets { top: 0.0, left: radius, bottom: 0.0, right: radius });
    image.setResizingMode(NSImageResizingMode::Stretch);
    image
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
    let glass = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(main), frame);
    glass.setMaterial(NSVisualEffectMaterial::HUDWindow);
    glass.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    glass.setState(NSVisualEffectState::Active);
    glass.setMaskImage(Some(&pill()));
    let icon = NSImageView::initWithFrame(NSImageView::alloc(main), rect(18.0, (HUD_HEIGHT - 24.0) / 2.0, 24.0, 24.0));
    icon.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
    icon.setContentTintColor(Some(&NSColor::labelColor()));
    let label = NSTextField::labelWithString(&NSString::new(), main);
    label.setFont(Some(&NSFont::systemFontOfSize(15.0)));
    label.setAlignment(NSTextAlignment::Left);
    glass.addSubview(&icon);
    glass.addSubview(&label);
    window.setContentView(Some(&glass));
    Hud { window, icon, label }
}

/// Shows one extra menu bar icon, or changes it. `pressed` runs on the main thread.
pub fn show_icon(icon: &str, label: &str, pressed: impl Fn() + Send + 'static) {
    let (icon, label) = (icon.to_owned(), label.to_owned());
    on_main(move |main| {
        ICON.with_borrow_mut(|slot| {
            let item = match slot.take() {
                Some(old) => old.item,
                None => NSStatusBar::systemStatusBar().statusItemWithLength(VARIABLE_LENGTH),
            };
            let target = Target::new(pressed);
            if let Some(button) = item.button(main) {
                let label = NSString::from_str(&label);
                button.setImage(symbol(&icon).as_deref());
                button.setToolTip(Some(&label));
                unsafe {
                    let _: () = msg_send![&button, setAccessibilityLabel: &*label];
                    button.setTarget(Some(&target));
                    button.setAction(Some(sel!(press:)));
                }
            }
            *slot = Some(Icon { item, _target: target });
        });
    });
}

pub fn hide_icon() {
    on_main(|_| {
        if let Some(icon) = ICON.take() {
            NSStatusBar::systemStatusBar().removeStatusItem(&icon.item);
        }
    });
}
