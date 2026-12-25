//! A small window for choosing one of a few named colors, with a preview.

use crate::main_thread;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSBackingStoreType, NSBox, NSBoxType, NSButton, NSColor, NSFont, NSImage,
    NSImageSymbolConfiguration, NSPanel, NSTextAlignment, NSTextField, NSTitlePosition, NSView, NSWindowStyleMask,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSInteger, NSString};
use std::cell::{Cell, RefCell};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swatch {
    pub id: &'static str,
    pub title: &'static str,
    pub rgb: [u8; 3],
}

pub type Section = (&'static str, &'static [Swatch]);

const WIDTH: f64 = 340.0;
const MARGIN: f64 = 20.0;
const SWATCH: f64 = 32.0;
const SECTION: f64 = 64.0;
const PREVIEW: f64 = 48.0;
const FOOTER: f64 = 56.0;

struct Ivars {
    swatches: Vec<Swatch>,
    chosen: Cell<Option<usize>>,
    preview: Retained<NSBox>,
    name: Retained<NSTextField>,
    apply: RefCell<Option<Retained<NSButton>>>,
    panel: Retained<NSPanel>,
    /// `None` means reset.
    pick: Box<dyn Fn(Option<&'static str>)>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NitfixColorPanelController"]
    #[ivars = Ivars]
    struct Controller;

    impl Controller {
        #[unsafe(method(preview:))]
        fn preview(&self, sender: &NSButton) {
            self.select(usize::try_from(sender.tag()).ok());
        }

        #[unsafe(method(apply:))]
        fn apply(&self, _sender: &AnyObject) {
            let ivars = self.ivars();
            if let Some(swatch) = ivars.chosen.get().and_then(|index| ivars.swatches.get(index)) {
                (ivars.pick)(Some(swatch.id));
            }
            ivars.panel.close();
        }

        #[unsafe(method(reset:))]
        fn reset(&self, _sender: &AnyObject) {
            (self.ivars().pick)(None);
            self.ivars().panel.close();
        }
    }
);

impl Controller {
    fn select(&self, index: Option<usize>) {
        let ivars = self.ivars();
        let swatch = index.and_then(|index| ivars.swatches.get(index));
        ivars.chosen.set(swatch.and(index));
        let fill = swatch.map_or_else(NSColor::quaternaryLabelColor, |swatch| color(swatch.rgb));
        ivars.preview.setFillColor(&fill);
        let text = if swatch.is_some() { NSColor::whiteColor() } else { NSColor::secondaryLabelColor() };
        ivars.name.setTextColor(Some(&text));
        ivars.name.setStringValue(&NSString::from_str(swatch.map_or("Choose a color", |swatch| swatch.title)));
        if let Some(apply) = &*ivars.apply.borrow() {
            apply.setEnabled(swatch.is_some());
        }
    }
}

thread_local! {
    /// Controls do not keep their target alive.
    static OPEN: RefCell<Option<Retained<Controller>>> = const { RefCell::new(None) };
}

/// Shows the window, replacing one that is already open. `pick` runs on the main thread with the
/// chosen id, or `None` for the reset button.
pub fn show(
    title: &str,
    sections: &'static [Section],
    current: Option<String>,
    pick: impl Fn(Option<&'static str>) + Send + 'static,
) {
    let title = title.to_owned();
    main_thread::run(move || {
        let Some(main) = MainThreadMarker::new() else { return };
        let controller = build(main, &title, sections, current.as_deref(), Box::new(pick));
        let panel = controller.ivars().panel.clone();
        if let Some(old) = OPEN.replace(Some(controller)) {
            old.ivars().panel.close();
        }
        #[expect(deprecated, reason = "a menu bar app must take focus from the app in front")]
        NSApplication::sharedApplication(main).activateIgnoringOtherApps(true);
        panel.center();
        panel.makeKeyAndOrderFront(None);
    });
}

fn build(
    main: MainThreadMarker,
    title: &str,
    sections: &'static [Section],
    current: Option<&str>,
    pick: Box<dyn Fn(Option<&'static str>)>,
) -> Retained<Controller> {
    let height = MARGIN + sections.len() as f64 * SECTION + PREVIEW + FOOTER;
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(main),
        rect(0.0, 0.0, WIDTH, height),
        NSWindowStyleMask::Titled | NSWindowStyleMask::Closable,
        NSBackingStoreType::Buffered,
        false,
    );
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setTitle(&NSString::from_str(title));
    panel.setHidesOnDeactivate(false);
    let content = NSView::initWithFrame(NSView::alloc(main), rect(0.0, 0.0, WIDTH, height));
    panel.setContentView(Some(&content));

    let preview = NSBox::initWithFrame(NSBox::alloc(main), rect(MARGIN, FOOTER, WIDTH - 2.0 * MARGIN, PREVIEW));
    preview.setBoxType(NSBoxType::Custom);
    preview.setTitlePosition(NSTitlePosition::NoTitle);
    preview.setBorderWidth(0.0);
    preview.setCornerRadius(8.0);
    let name = NSTextField::labelWithString(&NSString::from_str(""), main);
    name.setAlignment(NSTextAlignment::Center);
    name.setFont(Some(&NSFont::boldSystemFontOfSize(13.0)));
    name.setFrame(rect(MARGIN, FOOTER + (PREVIEW - 18.0) / 2.0, WIDTH - 2.0 * MARGIN, 18.0));
    content.addSubview(&preview);
    content.addSubview(&name);

    let swatches: Vec<Swatch> = sections.iter().flat_map(|(_, swatches)| swatches.iter().copied()).collect();
    let chosen = swatches.iter().position(|swatch| Some(swatch.id) == current);
    let ivars = Ivars { swatches, chosen: Cell::new(None), preview, name, apply: RefCell::new(None), panel, pick };
    let controller: Retained<Controller> = unsafe { msg_send![super(Controller::alloc(main).set_ivars(ivars)), init] };
    let target: &AnyObject = &controller;

    let mut index = 0;
    for (row, (heading, swatches)) in sections.iter().enumerate() {
        let top = height - MARGIN - row as f64 * SECTION;
        let label = NSTextField::labelWithString(&NSString::from_str(heading), main);
        label.setFrame(rect(MARGIN, top - 18.0, WIDTH - 2.0 * MARGIN, 18.0));
        content.addSubview(&label);
        for (column, swatch) in swatches.iter().enumerate() {
            let button = swatch_button(swatch, target, main);
            button.setTag(index as NSInteger);
            button.setFrame(rect(MARGIN + column as f64 * (SWATCH + 8.0), top - 20.0 - SWATCH, SWATCH, SWATCH));
            content.addSubview(&button);
            index += 1;
        }
    }

    let button = |title: &str, action| unsafe {
        NSButton::buttonWithTitle_target_action(&NSString::from_str(title), Some(target), Some(action), main)
    };
    let reset = button("Reset", sel!(reset:));
    reset.setFrame(rect(MARGIN - 6.0, 12.0, 90.0, 32.0));
    let apply = button("Use color", sel!(apply:));
    apply.setFrame(rect(WIDTH - MARGIN - 104.0, 12.0, 110.0, 32.0));
    apply.setKeyEquivalent(&NSString::from_str("\r"));
    content.addSubview(&reset);
    content.addSubview(&apply);
    controller.ivars().apply.replace(Some(apply));
    controller.select(chosen);
    controller
}

fn swatch_button(swatch: &Swatch, target: &AnyObject, main: MainThreadMarker) -> Retained<NSButton> {
    let title = NSString::from_str(swatch.title);
    let image =
        NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str("circle.fill"), Some(&title))
            .and_then(|image| {
                image.imageWithSymbolConfiguration(&NSImageSymbolConfiguration::configurationWithPointSize_weight(
                    26.0, 0.0,
                ))
            });
    let button = unsafe { NSButton::buttonWithTitle_target_action(&title, Some(target), Some(sel!(preview:)), main) };
    if let Some(image) = image {
        button.setImage(Some(&image));
        button.setImagePosition(objc2_app_kit::NSCellImagePosition::ImageOnly);
    }
    button.setBordered(false);
    button.setContentTintColor(Some(&color(swatch.rgb)));
    button.setToolTip(Some(&title));
    button
}

fn color([red, green, blue]: [u8; 3]) -> Retained<NSColor> {
    let part = |value: u8| f64::from(value) / 255.0;
    NSColor::colorWithSRGBRed_green_blue_alpha(part(red), part(green), part(blue), 1.0)
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> CGRect {
    CGRect { origin: CGPoint { x, y }, size: CGSize { width, height } }
}
