//! Shows one picture in this app's own Quick Look panel, optionally with the markup tools open.

use crate::{log, main_thread, private, spotlight_meta};
use anyhow::{Context, Result, anyhow, bail};
use objc2::{
    AllocAnyThread, DefinedClass, MainThreadMarker, define_class, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, NSObject},
    sel,
};
use objc2_app_kit::NSApplication;
use objc2_foundation::NSURL;
use std::{
    cell::RefCell,
    ffi::CStr,
    io::ErrorKind,
    path::{Path, PathBuf},
    ptr,
    time::Duration,
};

const LIBRARY: &CStr = c"/System/Library/Frameworks/QuickLookUI.framework/QuickLookUI";
/// The preview loads in another process before it can be edited.
const TRIES: u32 = 50;
const PAUSE: Duration = Duration::from_millis(150);

struct Ivars {
    url: Retained<NSURL>,
    path: PathBuf,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "NitfixScreenshotSource"]
    #[ivars = Ivars]
    struct Source;

    impl Source {
        #[unsafe(method(numberOfPreviewItemsInPreviewPanel:))]
        fn count(&self, _panel: *mut AnyObject) -> isize {
            1
        }

        #[unsafe(method(previewPanel:previewItemAtIndex:))]
        fn item(&self, _panel: *mut AnyObject, _index: isize) -> *mut AnyObject {
            Retained::as_ptr(&self.ivars().url).cast_mut().cast()
        }

        #[unsafe(method(previewPanel:canEditItem:))]
        fn can_edit(&self, _panel: *mut AnyObject, _item: *mut AnyObject) -> bool {
            true
        }

        #[unsafe(method(previewPanel:didUpdateContentsOfPreviewItem:))]
        fn updated(&self, _panel: *mut AnyObject, _item: *mut AnyObject) {}

        #[unsafe(method(previewPanel:didSaveEditedCopyOfPreviewItem:atURL:))]
        fn saved(&self, _panel: *mut AnyObject, _item: *mut AnyObject, url: Option<&NSURL>) {
            let copy = url.and_then(|url| url.to_file_path());
            if let Some(Err(error)) = copy.map(|copy| keep_copy(&copy, &self.ivars().path)) {
                log::error(format_args!("saving the markup failed: {error}"));
            }
        }
    }
);

/// Quick Look hands over an edited copy when it may not change the original.
fn keep_copy(copy: &Path, original: &Path) -> Result<()> {
    if copy == original {
        return Ok(());
    }
    let folder = original.parent().context("The picture has no folder")?;
    let stem = original.file_stem().unwrap_or_default().to_string_lossy();
    let extension = copy.extension().or(original.extension()).unwrap_or_default().to_string_lossy();
    for number in 1..1000 {
        let suffix = if number == 1 { String::new() } else { format!(" {number}") };
        match spotlight_meta::move_new(copy, &folder.join(format!("{stem} edited{suffix}.{extension}"))) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            result => return Ok(result?),
        }
    }
    bail!("Too many edited copies")
}

thread_local! {
    /// The panel does not keep its source alive.
    static SOURCE: RefCell<Option<Retained<Source>>> = const { RefCell::new(None) };
}

fn panel() -> Option<Retained<AnyObject>> {
    let class = AnyClass::get(c"QLPreviewPanel")?;
    unsafe { msg_send![class, sharedPreviewPanel] }
}

fn open(path: PathBuf) -> Result<()> {
    let main = MainThreadMarker::new().context("Quick Look needs the main thread")?;
    let url = NSURL::from_file_path(&path).with_context(|| format!("{} is not a valid path", path.display()))?;
    let panel = panel().context("Quick Look is not available")?;
    let source = Source::alloc().set_ivars(Ivars { url, path });
    let source: Retained<Source> = unsafe { msg_send![super(source), init] };
    NSApplication::sharedApplication(main).activate();
    unsafe {
        let _: () = msg_send![&panel, makeKeyAndOrderFront: ptr::null::<AnyObject>()];
        // Becoming key looks for a controller among the app's windows and clears these.
        let _: () = msg_send![&panel, setDataSource: &*source];
        let _: () = msg_send![&panel, setDelegate: &*source];
        let _: () = msg_send![&panel, reloadData];
    }
    SOURCE.set(Some(source));
    Ok(())
}

/// `None` when the panel is gone, `Some(false)` while the picture still loads.
fn enter_markup() -> Option<bool> {
    let panel = panel()?;
    let visible: bool = unsafe { msg_send![&panel, isVisible] };
    let controller: Option<Retained<NSObject>> = unsafe { msg_send![&panel, windowController] };
    let controller = controller.filter(|_| visible)?;
    let responds = |selector| -> bool { unsafe { msg_send![&controller, respondsToSelector: selector] } };
    if !responds(sel!(markupEnabled)) || !responds(sel!(markup:)) || !responds(sel!(inMarkup)) {
        return None;
    }
    unsafe {
        if msg_send![&controller, inMarkup] {
            return Some(true);
        }
        if msg_send![&controller, markupEnabled] {
            let _: () = msg_send![&controller, markup: ptr::null::<AnyObject>()];
        }
        Some(msg_send![&controller, inMarkup])
    }
}

/// Opens the panel. With `markup` it waits until the drawing tools show, so call it from a
/// worker thread.
pub fn show(path: &Path, markup: bool) -> Result<()> {
    private::symbol(Some(LIBRARY), c"OBJC_CLASS_$_QLPreviewPanel")?;
    let path = path.to_owned();
    main_thread::call(move || open(path))??;
    if !markup {
        return Ok(());
    }
    for _ in 0..TRIES {
        std::thread::sleep(PAUSE);
        match main_thread::call(enter_markup)? {
            Some(true) => return Ok(()),
            Some(false) => {}
            None => bail!("The markup tools are not available"),
        }
    }
    Err(anyhow!("The markup tools did not open"))
}

/// Closes the panel when it is open.
pub fn close() {
    main_thread::run(|| {
        if let Some(panel) = panel() {
            unsafe {
                let _: () = msg_send![&panel, orderOut: ptr::null::<AnyObject>()];
            }
        }
        SOURCE.set(None);
    });
}

#[cfg(test)]
mod tests {
    use super::keep_copy;
    use std::fs;

    #[test]
    fn an_edited_copy_never_replaces_the_original_or_an_earlier_copy() -> anyhow::Result<()> {
        let dir = std::env::temp_dir().join(format!("nitfix-markup-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let (original, copy) = (dir.join("shot.png"), dir.join("draft.png"));
        fs::write(&original, "original")?;
        for text in ["one", "two"] {
            fs::write(&copy, text)?;
            keep_copy(&copy, &original)?;
        }
        assert_eq!(fs::read_to_string(&original)?, "original");
        assert_eq!(fs::read_to_string(dir.join("shot edited.png"))?, "one");
        assert_eq!(fs::read_to_string(dir.join("shot edited 2.png"))?, "two");
        fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
