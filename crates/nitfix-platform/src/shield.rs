//! Windows for the modes that lock input, and the checks that end them.

use crate::{main_thread, main_thread::AssertSend, screens};
use anyhow::{Result, anyhow};
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSFont, NSPanel, NSScreen, NSTextAlignment, NSTextField, NSWindowCollectionBehavior,
    NSWindowStyleMask,
};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGSessionCopyCurrentDictionary, CGShieldingWindowLevel};
use objc2_foundation::NSString;

const LINE: f64 = 24.0;
const NOTICE: CGSize = CGSize { width: 460.0, height: 44.0 };

/// Black windows over every display, or a small notice at the top of the main one. Closes when
/// dropped.
pub struct Shield {
    windows: Option<AssertSend<Vec<Retained<NSPanel>>>>,
    labels: Option<AssertSend<Vec<Retained<NSTextField>>>>,
}

impl Shield {
    /// Covers every display in black with `text` in the middle.
    pub fn black(text: &str) -> Result<Self> {
        Self::open(text, true)
    }

    /// Shows only `text` and leaves the displays visible.
    pub fn notice(text: &str) -> Result<Self> {
        Self::open(text, false)
    }

    fn open(text: &str, black: bool) -> Result<Self> {
        let text = text.to_owned();
        main_thread::call(move || {
            let main = MainThreadMarker::new()?;
            let screens = NSScreen::screens(main);
            let frames: Vec<CGRect> = if black {
                screens.iter().map(|screen| screen.frame()).collect()
            } else {
                screens.iter().take(1).map(|screen| top(screen.visibleFrame())).collect()
            };
            let (windows, labels) = frames.into_iter().map(|frame| panel(main, frame, &text, black)).unzip();
            // The windows are only used and released on the main thread.
            Some(unsafe { Self { windows: Some(AssertSend::new(windows)), labels: Some(AssertSend::new(labels)) } })
        })?
        .ok_or_else(|| anyhow!("The windows could not be shown"))
    }

    /// Leaves only the black.
    pub fn hide_text(&mut self) {
        if let Some(labels) = self.labels.take() {
            main_thread::run(move || labels.into_inner().iter().for_each(|label| label.setHidden(true)));
        }
    }
}

impl Drop for Shield {
    fn drop(&mut self) {
        let (windows, labels) = (self.windows.take(), self.labels.take());
        main_thread::run(move || {
            drop(labels.map(AssertSend::into_inner));
            for window in windows.map(AssertSend::into_inner).unwrap_or_default() {
                window.orderOut(None);
            }
        });
    }
}

fn top(visible: CGRect) -> CGRect {
    let x = visible.origin.x + (visible.size.width - NOTICE.width) / 2.0;
    let y = visible.origin.y + visible.size.height - NOTICE.height - 12.0;
    CGRect { origin: CGPoint { x, y }, size: NOTICE }
}

fn panel(main: MainThreadMarker, frame: CGRect, text: &str, black: bool) -> (Retained<NSPanel>, Retained<NSTextField>) {
    let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(main),
        frame,
        style,
        NSBackingStoreType::Buffered,
        false,
    );
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setHidesOnDeactivate(false);
    panel.setLevel(CGShieldingWindowLevel() as isize);
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle
            | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );
    panel.setIgnoresMouseEvents(!black);
    panel.setOpaque(black);
    panel.setHasShadow(false);
    let background = if black { NSColor::blackColor() } else { NSColor::colorWithWhite_alpha(0.0, 0.75) };
    panel.setBackgroundColor(Some(&background));
    let label = NSTextField::labelWithString(&NSString::from_str(text), main);
    label.setAlignment(NSTextAlignment::Center);
    label.setTextColor(Some(&NSColor::colorWithWhite_alpha(1.0, if black { 0.6 } else { 0.95 })));
    label.setFont(Some(&NSFont::systemFontOfSize(if black { 17.0 } else { 14.0 })));
    let y = (frame.size.height - LINE) / 2.0;
    label.setFrame(CGRect { origin: CGPoint { x: 0.0, y }, size: CGSize { width: frame.size.width, height: LINE } });
    if let Some(content) = panel.contentView() {
        content.addSubview(&label);
    }
    panel.setFrame_display(frame, true);
    panel.orderFrontRegardless();
    (panel, label)
}

/// Changes when a display is connected, removed or rearranged.
pub fn layout() -> Vec<crate::Rect> {
    screens::all().map(|screens| screens.into_iter().map(|screen| screen.frame).collect()).unwrap_or_default()
}

fn session<R>(key: &str, read: impl FnOnce(&CFType) -> Option<R>) -> Option<R> {
    let session = CGSessionCopyCurrentDictionary()?;
    let session: CFRetained<CFDictionary<CFString, CFType>> = unsafe { CFRetained::cast_unchecked(session) };
    read(&*session.get(&CFString::from_str(key))?)
}

/// Process that turned Secure Keyboard Entry on.
pub fn secure_input_owner() -> Option<i32> {
    session("kCGSSessionSecureInputPID", |value| value.downcast_ref::<CFNumber>()?.as_i32())
}

pub fn screen_locked() -> bool {
    session("CGSSessionScreenIsLocked", |value| Some(value.downcast_ref::<CFBoolean>()?.as_bool())).unwrap_or(false)
}
