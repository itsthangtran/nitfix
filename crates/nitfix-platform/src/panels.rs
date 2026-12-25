//! Dialogs, file panels, silent printing and the file comparison window.
//!
//! Alerts are shown by the system for us, so a worker thread can wait for an answer while the
//! main thread stays free.

use crate::{log, main_thread, pasteboard, process::ScriptError};
use anyhow::{Context, Result, anyhow, bail};
use block2::RcBlock;
use objc2::{
    AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyObject, ProtocolObject},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSAttributedStringDocumentFormats, NSAutoresizingMaskOptions, NSBackingStoreType, NSButton, NSColor,
    NSDragOperation, NSDraggingInfo, NSEvent, NSEventModifierFlags, NSFloatingWindowLevel, NSFont, NSFontAttributeName,
    NSForegroundColorAttributeName, NSImage, NSImageScaling, NSImageView, NSModalResponse, NSModalResponseOK,
    NSOpenPanel, NSPasteboardTypeFileURL, NSPrintInfo, NSPrintOperation, NSPrintingPaginationMode,
    NSRunningApplication, NSScrollView, NSTextField, NSTextView, NSView, NSWindow, NSWindowStyleMask, NSWorkspace,
    NSWorkspaceOpenConfiguration,
};
use objc2_core_foundation::{
    CFArray, CFDictionary, CFRetained, CFString, CFType, CFUserNotification, kCFUserNotificationAlertHeaderKey,
    kCFUserNotificationAlertMessageKey, kCFUserNotificationAlternateButtonTitleKey,
    kCFUserNotificationCautionAlertLevel, kCFUserNotificationDefaultButtonTitleKey, kCFUserNotificationPlainAlertLevel,
    kCFUserNotificationPopUpTitlesKey,
};
use objc2_foundation::{
    NSArray, NSAttributedString, NSAttributedStringKey, NSDictionary, NSError, NSMutableAttributedString, NSPoint,
    NSRect, NSSize, NSString, NSURL,
};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError, mpsc},
    time::Duration,
};

struct Dialog<'a> {
    title: &'a str,
    message: &'a str,
    button: &'a str,
    cancel: Option<&'a str>,
    choices: &'a [String],
    level: usize,
}

impl Dialog<'_> {
    fn show(&self) -> Result<CFRetained<CFUserNotification>> {
        let mut keys: Vec<&CFString> = Vec::new();
        let mut values: Vec<CFRetained<CFType>> = Vec::new();
        let mut add = |key: Option<&'static CFString>, value: CFRetained<CFType>| {
            if let Some(key) = key {
                keys.push(key);
                values.push(value);
            }
        };
        let text = |text: &str| -> CFRetained<CFType> { CFString::from_str(text).into() };
        unsafe {
            add(kCFUserNotificationAlertHeaderKey, text(self.title));
            add(kCFUserNotificationAlertMessageKey, text(self.message));
            add(kCFUserNotificationDefaultButtonTitleKey, text(self.button));
            if let Some(cancel) = self.cancel {
                add(kCFUserNotificationAlternateButtonTitleKey, text(cancel));
            }
            if !self.choices.is_empty() {
                let choices: Vec<_> = self.choices.iter().map(|choice| CFString::from_str(choice)).collect();
                add(
                    kCFUserNotificationPopUpTitlesKey,
                    CFRetained::cast_unchecked(CFArray::from_retained_objects(&choices)),
                );
            }
        }
        let values: Vec<&CFType> = values.iter().map(|value| &**value).collect();
        let content = CFDictionary::from_slices(&keys, &values);
        let mut error = 0;
        unsafe { CFUserNotification::new(None, 0.0, self.level, &mut error, Some(content.as_opaque())) }
            .ok_or_else(|| anyhow!("The dialog could not be shown ({error})"))
    }

    /// Blocks until the user answers. The number is the chosen entry of `choices`.
    fn ask(&self) -> Result<Option<usize>> {
        if main_thread::is_main() {
            bail!("The main thread cannot wait for a dialog");
        }
        let dialog = self.show()?;
        let mut response = 0;
        if unsafe { dialog.receive_response(0.0, &mut response) } != 0 {
            bail!("The dialog was interrupted");
        }
        // The low bits name the button and the high byte the chosen row.
        Ok((response & 0b11 == 0).then_some(response >> 24))
    }
}

/// Messages of alerts the user has not closed yet.
static OPEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Open(String);

impl Open {
    fn new(message: &str) -> Self {
        OPEN.lock().unwrap_or_else(PoisonError::into_inner).push(message.to_owned());
        Self(message.to_owned())
    }
}

impl std::ops::Drop for Open {
    fn drop(&mut self) {
        let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(at) = open.iter().position(|message| *message == self.0) {
            open.swap_remove(at);
        }
    }
}

/// The one way to tell the user that something failed. Returns at once. Shows nothing when the
/// user cancelled, or while an alert with the same message is open, such as one the feature
/// already showed or one from a hotkey pressed again.
pub fn failure(title: &str, error: &anyhow::Error) {
    if let Some(message) = failure_text(error) {
        alert(title, &message);
    }
}

fn failure_text(error: &anyhow::Error) -> Option<String> {
    if error.chain().any(|cause| cause.downcast_ref() == Some(&ScriptError::Cancelled)) {
        return None;
    }
    let message = format!("{error:#}");
    (!is_open(&message)).then_some(message)
}

fn is_open(message: &str) -> bool {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner).iter().any(|open| open == message)
}

/// Shows a message and returns at once.
pub fn alert(title: &str, message: &str) {
    notify(
        Dialog { title, message, button: "OK", cancel: None, choices: &[], level: kCFUserNotificationPlainAlertLevel },
        || {},
    );
}

/// Shows a message with a button that does something about it, and returns at once. `act` runs on
/// its own thread. Shows nothing while an alert with the same message is open.
pub fn offer(title: &str, message: &str, button: &str, act: impl FnOnce() + Send + 'static) {
    if !is_open(message) {
        let level = kCFUserNotificationPlainAlertLevel;
        notify(Dialog { title, message, button, cancel: Some("Cancel"), choices: &[], level }, act);
    }
}

fn notify(dialog: Dialog, act: impl FnOnce() + Send + 'static) {
    let open = Open::new(dialog.message);
    match dialog.show() {
        // The dialog closes when its object goes away, so a thread keeps it until the answer.
        Ok(dialog) => {
            let dialog = unsafe { main_thread::AssertSend::new(dialog) };
            let waiting = std::thread::Builder::new().name("nitfix-alert".into()).spawn(move || {
                let mut response = 0;
                let status = unsafe { dialog.get().receive_response(0.0, &mut response) };
                drop(open);
                // The low bits name the button. Zero is the default one.
                if status == 0 && response & 0b11 == 0 {
                    act();
                }
            });
            if let Err(error) = waiting {
                log::error(format_args!("alert: {error}"));
            }
        }
        Err(error) => log::error(format_args!("alert: {error}")),
    }
}

/// Asks before something that cannot be undone. Call from a worker thread.
pub fn confirm(title: &str, message: &str, button: &str) -> Result<bool> {
    let level = kCFUserNotificationCautionAlertLevel;
    Ok(Dialog { title, message, button, cancel: Some("Cancel"), choices: &[], level }.ask()?.is_some())
}

/// Lets the user pick one row from a menu. `None` when cancelled. Call from a worker thread.
pub fn choose(title: &str, message: &str, button: &str, choices: &[String]) -> Result<Option<usize>> {
    let level = kCFUserNotificationPlainAlertLevel;
    let chosen = Dialog { title, message, button, cancel: Some("Cancel"), choices, level }.ask()?;
    Ok(chosen.filter(|index| *index < choices.len()))
}

/// Brings this app's windows above the app in use. Main thread only.
#[allow(deprecated, reason = "the cooperative replacement does not bring a background app forward")]
pub(crate) fn come_forward() {
    if let Some(main) = MainThreadMarker::new() {
        NSApplication::sharedApplication(main).activateIgnoringOtherApps(true);
    }
}

/// Whether Shift is held right now.
pub fn shift_held() -> bool {
    NSEvent::modifierFlags_class().contains(NSEventModifierFlags::Shift)
}

#[derive(Clone, Debug, Default)]
pub struct Choice<'a> {
    pub message: &'a str,
    pub button: &'a str,
    /// Folder the panel starts in; otherwise the last one used.
    pub start: Option<&'a Path>,
    pub files: bool,
    pub folders: bool,
    pub multiple: bool,
}

/// Shows an open panel and waits. Empty when cancelled. Call from a worker thread.
pub fn choose_paths(choice: &Choice) -> Result<Vec<PathBuf>> {
    if main_thread::is_main() {
        bail!("The main thread cannot wait for a panel");
    }
    let (message, button, start) =
        (choice.message.to_owned(), choice.button.to_owned(), choice.start.map(Path::to_owned));
    let (files, folders, multiple) = (choice.files, choice.folders, choice.multiple);
    let (tx, rx) = mpsc::channel();
    main_thread::run(move || {
        let Some(main) = MainThreadMarker::new() else { return };
        let panel = NSOpenPanel::openPanel(main);
        panel.setCanChooseFiles(files);
        panel.setCanChooseDirectories(folders);
        panel.setAllowsMultipleSelection(multiple);
        panel.setCanCreateDirectories(true);
        panel.setMessage(Some(&NSString::from_str(&message)));
        panel.setPrompt(Some(&NSString::from_str(&button)));
        if let Some(start) = start.and_then(NSURL::from_file_path) {
            panel.setDirectoryURL(Some(&start));
        }
        panel.setLevel(NSFloatingWindowLevel);
        let shown = panel.clone();
        let done = RcBlock::new(move |response: NSModalResponse| {
            let chosen = if response == NSModalResponseOK {
                shown.URLs().iter().filter_map(|url| url.to_file_path()).collect()
            } else {
                Vec::new()
            };
            let _ = tx.send(chosen);
        });
        come_forward();
        panel.beginWithCompletionHandler(&done);
        panel.makeKeyAndOrderFront(None);
        panel.orderFrontRegardless();
    });
    rx.recv().map_err(|_| anyhow!("The panel could not be shown"))
}

/// Prints an image or a document of text on the default printer without a dialog.
pub fn print(path: &Path, image: bool) -> Result<()> {
    let path = path.to_owned();
    let (tx, rx) = mpsc::channel();
    main_thread::run(move || {
        let _ = tx.send(autoreleasepool(|_| print_now(&path, image)));
    });
    // Spooling a large file can take longer than an ordinary main thread call.
    rx.recv_timeout(Duration::from_secs(120)).map_err(|_| anyhow!("Printing did not finish"))?
}

fn print_now(path: &Path, image: bool) -> Result<()> {
    let main = MainThreadMarker::new().context("not on the main thread")?;
    let url = NSURL::from_file_path(path).with_context(|| format!("{} is not a valid path", path.display()))?;
    let printer =
        NSPrintInfo::defaultPrinter().ok_or_else(|| anyhow!("Add a default printer in System Settings first"))?;
    let info = unsafe { NSPrintInfo::initWithDictionary(NSPrintInfo::alloc(), &NSDictionary::new()) };
    info.setPrinter(&printer);
    let (paper, left, right) = (info.paperSize(), info.leftMargin(), info.rightMargin());
    let size =
        NSSize { width: paper.width - left - right, height: paper.height - info.topMargin() - info.bottomMargin() };
    let frame = NSRect { origin: NSPoint { x: 0.0, y: 0.0 }, size };
    let view: Retained<NSView> = if image {
        let picture = NSImage::initWithContentsOfURL(NSImage::alloc(), &url)
            .ok_or_else(|| anyhow!("The image could not be read"))?;
        let view = NSImageView::imageViewWithImage(&picture, main);
        view.setImageScaling(NSImageScaling::ScaleProportionallyDown);
        view.setFrame(frame);
        info.setHorizontalPagination(NSPrintingPaginationMode::Fit);
        info.setVerticalPagination(NSPrintingPaginationMode::Fit);
        Retained::into_super(Retained::into_super(view))
    } else {
        let text = unsafe {
            NSAttributedString::initWithURL_options_documentAttributes_error(
                NSAttributedString::alloc(),
                &url,
                &NSDictionary::new(),
                None,
            )
        }
        .map_err(|error| anyhow!("{}", error.localizedDescription()))?;
        let view = NSTextView::initWithFrame(NSTextView::alloc(main), frame);
        view.setHorizontallyResizable(false);
        view.setVerticallyResizable(true);
        if let Some(storage) = unsafe { view.textStorage() } {
            storage.setAttributedString(&text);
        }
        view.sizeToFit();
        info.setHorizontalPagination(NSPrintingPaginationMode::Fit);
        info.setVerticalPagination(NSPrintingPaginationMode::Automatic);
        info.setVerticallyCentered(false);
        Retained::into_super(Retained::into_super(view))
    };
    let job = NSPrintOperation::printOperationWithView_printInfo(&view, &info);
    job.setShowsPrintPanel(false);
    job.setShowsProgressPanel(false);
    if job.runOperation() { Ok(()) } else { bail!("{} could not be printed", path.display()) }
}

/// Hands a file to the app that opens it, asking it to print instead. The app may show a dialog.
pub fn print_with_app(path: &Path) -> Result<()> {
    let url = NSURL::from_file_path(path).with_context(|| format!("{} is not a valid path", path.display()))?;
    let workspace = NSWorkspace::sharedWorkspace();
    let app =
        workspace.URLForApplicationToOpenURL(&url).ok_or_else(|| anyhow!("No app can print {}", path.display()))?;
    let configuration = NSWorkspaceOpenConfiguration::configuration();
    configuration.setForPrinting(true);
    configuration.setActivates(false);
    let (tx, rx) = mpsc::channel();
    let done = RcBlock::new(move |_: *mut NSRunningApplication, error: *mut NSError| {
        let _ = tx.send(unsafe { error.as_ref() }.map(|error| error.localizedDescription().to_string()));
    });
    workspace.openURLs_withApplicationAtURL_configuration_completionHandler(
        &NSArray::from_slice(&[&*url]),
        &app,
        &configuration,
        Some(&done),
    );
    // A slow launch is not a failure.
    match rx.recv_timeout(Duration::from_secs(30)) {
        Ok(Some(message)) => bail!(message),
        _ => Ok(()),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Comparison {
    Added(Vec<PathBuf>),
    Cleared,
}

/// Runs on the main thread, so it must only hand the change on.
type Handler = fn(Comparison);

struct Drop {
    handler: Handler,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NitfixComparisonView"]
    #[ivars = Drop]
    struct DropView;

    impl DropView {
        #[unsafe(method(draggingEntered:))]
        fn dragging_entered(&self, _info: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            NSDragOperation::Copy
        }

        #[unsafe(method(draggingUpdated:))]
        fn dragging_updated(&self, _info: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            NSDragOperation::Copy
        }

        #[unsafe(method(performDragOperation:))]
        fn perform_drag(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            let paths = pasteboard::read_paths(&info.draggingPasteboard());
            let any = !paths.is_empty();
            if any {
                (self.ivars().handler)(Comparison::Added(paths));
            }
            any
        }

        #[unsafe(method(addFiles:))]
        fn add_files(&self, _sender: Option<&AnyObject>) {
            let handler = self.ivars().handler;
            // The panel is waited for on another thread and its answer is only handed on.
            let asked = std::thread::Builder::new().name("nitfix-panel".into()).spawn(move || {
                let choice = Choice { message: "Choose files to compare", button: "Add", files: true, multiple: true, ..Choice::default() };
                match choose_paths(&choice) {
                    Ok(paths) if !paths.is_empty() => handler(Comparison::Added(paths)),
                    Ok(_) => {}
                    Err(error) => log::error(format_args!("comparison: {error}")),
                }
            });
            if let Err(error) = asked {
                log::error(format_args!("comparison: {error}"));
            }
        }

        #[unsafe(method(clearFiles:))]
        fn clear_files(&self, _sender: Option<&AnyObject>) {
            (self.ivars().handler)(Comparison::Cleared);
        }
    }
);

struct ComparisonWindow {
    window: Retained<NSWindow>,
    text: Retained<NSTextView>,
}

thread_local! {
    static COMPARISON: RefCell<Option<ComparisonWindow>> = const { RefCell::new(None) };
}

/// Fills the comparison window with headed lists. `front` opens it or brings it forward; without
/// it, a window the user closed stays closed.
pub fn show_comparison(sections: Vec<(String, Vec<String>)>, front: bool, handler: fn(Comparison)) {
    main_thread::run(move || {
        let Some(main) = MainThreadMarker::new() else { return };
        COMPARISON.with_borrow_mut(|slot| {
            let shown = slot.get_or_insert_with(|| build_comparison(main, handler));
            if let Some(storage) = unsafe { shown.text.textStorage() } {
                storage.setAttributedString(&styled(&sections));
            }
            if front {
                come_forward();
                shown.window.makeKeyAndOrderFront(None);
                shown.window.orderFrontRegardless();
            }
        });
    });
}

fn build_comparison(main: MainThreadMarker, handler: Handler) -> ComparisonWindow {
    let rect =
        |x: f64, y: f64, width: f64, height: f64| NSRect { origin: NSPoint { x, y }, size: NSSize { width, height } };
    let area = rect(0.0, 0.0, 520.0, 420.0);
    let style = NSWindowStyleMask::Titled
        | NSWindowStyleMask::Closable
        | NSWindowStyleMask::Resizable
        | NSWindowStyleMask::Miniaturizable;
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(main),
            area,
            style,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(&NSString::from_str("Compare files"));
    window.setContentMinSize(NSSize { width: 360.0, height: 240.0 });
    window.center();

    let view = DropView::alloc(main).set_ivars(Drop { handler });
    let view: Retained<DropView> = unsafe { msg_send![super(view), initWithFrame: area] };
    view.registerForDraggedTypes(&NSArray::from_slice(&[unsafe { NSPasteboardTypeFileURL }]));

    let hint = NSTextField::labelWithString(&NSString::from_str("Drop files here to compare them too."), main);
    hint.setFrame(rect(16.0, 18.0, 280.0, 20.0));
    hint.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMaxXMargin | NSAutoresizingMaskOptions::ViewMaxYMargin);
    view.addSubview(&hint);

    let target: &AnyObject = &view;
    let buttons = [("Clear", sel!(clearFiles:), 312.0, 80.0), ("Add files…", sel!(addFiles:), 396.0, 108.0)];
    for (title, action, x, width) in buttons {
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(&NSString::from_str(title), Some(target), Some(action), main)
        };
        button.setFrame(rect(x, 12.0, width, 32.0));
        button
            .setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinXMargin | NSAutoresizingMaskOptions::ViewMaxYMargin);
        view.addSubview(&button);
    }

    let scroll = NSScrollView::initWithFrame(NSScrollView::alloc(main), rect(0.0, 56.0, 520.0, 364.0));
    scroll.setHasVerticalScroller(true);
    scroll.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    let size = scroll.contentSize();
    let text = NSTextView::initWithFrame(NSTextView::alloc(main), rect(0.0, 0.0, size.width, size.height));
    text.setEditable(false);
    text.setSelectable(true);
    text.setVerticallyResizable(true);
    text.setHorizontallyResizable(false);
    text.setMaxSize(NSSize { width: f64::MAX, height: f64::MAX });
    text.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
    text.setTextContainerInset(NSSize { width: 12.0, height: 12.0 });
    scroll.setDocumentView(Some(&text));
    view.addSubview(&scroll);
    window.setContentView(Some(&view));
    ComparisonWindow { window, text }
}

fn styled(sections: &[(String, Vec<String>)]) -> Retained<NSMutableAttributedString> {
    let all = NSMutableAttributedString::new();
    let add = |text: &str, font: Retained<NSFont>, color: Retained<NSColor>| {
        let keys: [&NSAttributedStringKey; 2] = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
        let values: [&AnyObject; 2] = [&font, &color];
        let attributes = NSDictionary::from_slices(&keys, &values);
        let part = unsafe {
            NSAttributedString::initWithString_attributes(
                NSAttributedString::alloc(),
                &NSString::from_str(text),
                Some(&attributes),
            )
        };
        all.appendAttributedString(&part);
    };
    for (index, (title, rows)) in sections.iter().enumerate() {
        let gap = if index == 0 { "" } else { "\n" };
        add(&format!("{gap}{title}\n"), NSFont::boldSystemFontOfSize(13.0), NSColor::labelColor());
        for row in rows {
            add(&format!("{row}\n"), NSFont::systemFontOfSize(12.0), NSColor::secondaryLabelColor());
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failures_the_user_already_knows_about_stay_quiet() {
        let error = anyhow!("disk is full").context("Copying");
        assert_eq!(failure_text(&error).as_deref(), Some("Copying: disk is full"));
        let open = (Open::new("Copying: disk is full"), Open::new("Copying: disk is full"));
        drop(open.0);
        assert_eq!(failure_text(&error), None);
        drop(open.1);
        assert!(failure_text(&error).is_some());
        assert_eq!(failure_text(&anyhow::Error::from(ScriptError::Cancelled).context("Asking")), None);
    }
}
