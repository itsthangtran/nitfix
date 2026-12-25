//! Small windows of our own: the hold-to-quit timer, the poof cloud, questions and file pickers.

use crate::main_thread;
use anyhow::{Result, anyhow, bail};
use block2::RcBlock;
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSApplication, NSBackingStoreType, NSColor, NSFloatingWindowLevel, NSFont,
    NSModalResponseOK, NSOpenPanel, NSPanel, NSPopUpMenuWindowLevel, NSScreen, NSTextAlignment, NSTextField, NSView,
    NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
    NSWindowCollectionBehavior, NSWindowStyleMask, NSWorkspace,
};
use objc2_core_foundation::{CFRunLoop, CGPoint, CGRect, CGSize, kCFRunLoopCommonModes};
use objc2_foundation::{NSArray, NSNumber, NSString, NSURL, NSValue};
use objc2_quartz_core::{CABasicAnimation, CALayer, CAMediaTiming, kCAFillModeForwards};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    sync::mpsc,
    time::Duration,
};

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
            animate(&bar, "transform.scale.x", &NSNumber::new_f64(0.0), &NSNumber::new_f64(1.0), duration);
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

fn animate(layer: &CALayer, key: &str, from: &NSValue, to: &NSValue, duration: Duration) {
    let animation = CABasicAnimation::animationWithKeyPath(Some(&NSString::from_str(key)));
    unsafe {
        animation.setFromValue(Some(from));
        animation.setToValue(Some(to));
        animation.setFillMode(kCAFillModeForwards);
    }
    animation.setDuration(duration.as_secs_f64());
    animation.setRemovedOnCompletion(false);
    layer.addAnimation_forKey(&animation, Some(&NSString::from_str(key)));
}

/// Offset from the center, radius and gray level of each puff.
const PUFFS: [(f64, f64, f64, f64); 9] = [
    (0.0, 0.0, 13.0, 0.97),
    (-13.0, 3.0, 9.0, 0.90),
    (12.0, 5.0, 10.0, 0.93),
    (-6.0, 13.0, 9.0, 0.98),
    (8.0, -12.0, 9.0, 0.88),
    (-9.0, -10.0, 8.0, 0.94),
    (4.0, 15.0, 7.0, 0.91),
    (17.0, -5.0, 6.0, 0.96),
    (-18.0, -4.0, 6.0, 0.92),
];
const POOF: Duration = Duration::from_millis(420);

/// Plays a cloud that puffs up and scatters around a global point.
pub fn poof((x, y): (f64, f64)) {
    main_thread::run(move || {
        const SIDE: f64 = 110.0;
        let Some(main) = MainThreadMarker::new() else { return };
        let top = NSScreen::screens(main).firstObject().map_or(0.0, |screen| screen.frame().size.height);
        let panel = panel(main, rect(x - SIDE / 2.0, top - y - SIDE / 2.0, SIDE, SIDE));
        let view = NSView::initWithFrame(NSView::alloc(main), rect(0.0, 0.0, SIDE, SIDE));
        view.setWantsLayer(true);
        let Some(canvas) = view.layer() else { return };
        for (dx, dy, radius, gray) in PUFFS {
            let puff = CALayer::layer();
            puff.setFrame(rect(SIDE / 2.0 + dx - radius, SIDE / 2.0 + dy - radius, radius * 2.0, radius * 2.0));
            puff.setCornerRadius(radius);
            puff.setBackgroundColor(Some(
                &NSColor::colorWithSRGBRed_green_blue_alpha(gray, gray, gray, 0.95).CGColor(),
            ));
            puff.setBorderWidth(0.75);
            puff.setBorderColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(0.6, 0.6, 0.62, 0.7).CGColor()));
            canvas.addSublayer(&puff);
            animate(&puff, "transform.scale", &NSNumber::new_f64(0.45), &NSNumber::new_f64(1.35), POOF);
            animate(&puff, "transform.translation.x", &NSNumber::new_f64(0.0), &NSNumber::new_f64(dx * 0.9), POOF);
            animate(&puff, "transform.translation.y", &NSNumber::new_f64(0.0), &NSNumber::new_f64(dy * 0.9), POOF);
            animate(&puff, "opacity", &NSNumber::new_f64(1.0), &NSNumber::new_f64(0.0), POOF);
        }
        panel.setContentView(Some(&view));
        panel.orderFrontRegardless();
        let panel = unsafe { main_thread::AssertSend::new(panel) };
        let closed = std::thread::Builder::new().name("nitfix-poof".into()).spawn(move || {
            std::thread::sleep(POOF);
            // Back on the main thread, where the panel was made.
            main_thread::run(move || {
                let panel = panel.into_inner();
                panel.orderOut(None);
                panel.close();
            });
        });
        if let Err(error) = closed {
            crate::log::error(format_args!("the poof could not end: {error}"));
        }
    });
}

/// Runs `work` straight from the main run loop and waits for it, however long the person takes.
/// A dialog inside a main queue block would stall every other main queue user.
fn from_run_loop<R: Send + 'static>(work: impl FnOnce(MainThreadMarker) -> R + Send + 'static) -> Result<R> {
    if main_thread::is_main() {
        bail!("A question must be asked from a worker thread");
    }
    let (tx, rx) = mpsc::channel();
    let work = Cell::new(Some(work));
    let block = RcBlock::new(move || {
        if let (Some(work), Some(main)) = (work.take(), MainThreadMarker::new()) {
            let _ = tx.send(work(main));
        }
    });
    let run_loop = CFRunLoop::main().ok_or_else(|| anyhow!("The main thread is not running"))?;
    unsafe { run_loop.perform_block(kCFRunLoopCommonModes.map(|mode| mode.as_ref()), Some(&block)) };
    run_loop.wake_up();
    drop(block);
    rx.recv().map_err(|_| anyhow!("The question could not be shown"))
}

#[derive(Clone, Debug, Default)]
pub struct Question {
    pub title: String,
    pub text: String,
    /// The first one is the default. The last one also answers Escape.
    pub buttons: Vec<String>,
    /// Shows the icon of this file.
    pub icon: Option<PathBuf>,
}

/// Shows an alert and waits for the index of the clicked button. Call it from a worker thread.
pub fn ask(question: Question) -> Result<usize> {
    from_run_loop(move |main| {
        let alert = NSAlert::new(main);
        alert.setMessageText(&NSString::from_str(&question.title));
        alert.setInformativeText(&NSString::from_str(&question.text));
        for (index, title) in question.buttons.iter().enumerate() {
            let button = alert.addButtonWithTitle(&NSString::from_str(title));
            if index > 0 && index + 1 == question.buttons.len() {
                button.setKeyEquivalent(&NSString::from_str("\u{1b}"));
            }
        }
        if let Some(icon) = &question.icon {
            let icon = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(&icon.to_string_lossy()));
            unsafe { alert.setIcon(Some(&icon)) };
        }
        bring_forward(main);
        alert.window().setLevel(NSFloatingWindowLevel);
        usize::try_from(alert.runModal() - NSAlertFirstButtonReturn).unwrap_or_default()
    })
}

/// Shows an open panel for files with this extension and waits for the choice. Empty when the
/// person cancels. Call it from a worker thread.
pub fn choose_files(message: &str, extension: &'static str, folder: Option<&Path>, many: bool) -> Result<Vec<PathBuf>> {
    let (message, folder) = (message.to_owned(), folder.map(Path::to_owned));
    from_run_loop(move |main| {
        let panel = NSOpenPanel::openPanel(main);
        panel.setMessage(Some(&NSString::from_str(&message)));
        panel.setAllowsMultipleSelection(many);
        panel.setCanChooseDirectories(false);
        #[expect(deprecated, reason = "takes plain extensions, also ones no installed app declares")]
        panel.setAllowedFileTypes(Some(&NSArray::from_retained_slice(&[NSString::from_str(extension)])));
        panel.setDirectoryURL(folder.and_then(NSURL::from_file_path).as_deref());
        bring_forward(main);
        panel.setLevel(NSFloatingWindowLevel);
        if panel.runModal() != NSModalResponseOK {
            return Vec::new();
        }
        panel.URLs().iter().filter_map(|url| url.to_file_path()).collect()
    })
}

/// A menu bar app is never active on its own, and its dialogs would open behind other windows.
fn bring_forward(main: MainThreadMarker) {
    #[expect(deprecated, reason = "the cooperative replacement does not bring a menu bar app forward")]
    NSApplication::sharedApplication(main).activateIgnoringOtherApps(true);
}

/// Shows a message and waits until it is closed. Call it from a worker thread.
pub fn tell(title: &str, text: &str) -> Result<()> {
    ask(Question { title: title.into(), text: text.into(), buttons: vec!["OK".into()], icon: None }).map(drop)
}
