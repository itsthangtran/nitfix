//! Finder through in-process Apple events, which answer in milliseconds where `osascript` needs a
//! new process, plus the panels, key lookup and file operations the Finder features share.
//! Everything that talks to Finder needs the Automation permission.

use crate::{main_thread, process::ScriptError, synth};
use anyhow::{Context, Result, anyhow};
use block2::RcBlock;
use objc2::{
    MainThreadMarker,
    rc::{Retained, autoreleasepool},
    runtime::AnyObject,
};
use objc2_app_kit::{
    NSApplication, NSBitmapImageFileType, NSBitmapImageRep, NSImageCompressionFactor, NSModalResponse,
    NSModalResponseOK, NSOpenPanel,
};
use objc2_core_foundation::{CFRetained, CFString, CGPoint};
use objc2_core_graphics::{CGEvent, CGEventField, CGEventFlags, CGEventTapLocation, CGEventType, CGMouseButton};
use objc2_foundation::{
    NSAppleEventDescriptor as Descriptor, NSAppleEventSendOptions, NSData, NSDictionary, NSError, NSFileManager,
    NSNumber, NSString, NSURL,
};
use std::{
    collections::HashMap,
    ffi::{CString, c_void},
    io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    time::Duration,
};

const FINDER: &str = "com.apple.finder";
const TIMEOUT: f64 = 3.0;

const fn code(text: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*text)
}

type Answer<T> = std::result::Result<T, ScriptError>;

/// A Finder window. Every tab is one.
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub id: i32,
    /// `None` for places without a folder, such as Recents or a search.
    pub folder: Option<PathBuf>,
    pub view: View,
}

/// The view as Finder's own four character code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View(u32);

impl View {
    pub const LIST: Self = Self(code(b"lsvw"));
}

fn failed(message: impl Into<String>) -> ScriptError {
    ScriptError::Failed { code: 0, message: message.into() }
}

fn error(code: i32, message: String) -> ScriptError {
    match code {
        -1743 | -1744 => ScriptError::NotAllowed,
        -600 | -609 => ScriptError::NotRunning,
        -1712 => ScriptError::Timeout,
        -128 => ScriptError::Cancelled,
        _ => ScriptError::Failed { code, message },
    }
}

fn send(class: &[u8; 4], id: &[u8; 4], params: &[(&[u8; 4], &Descriptor)]) -> Answer<Retained<Descriptor>> {
    let target = Descriptor::descriptorWithBundleIdentifier(&NSString::from_str(FINDER));
    let event = Descriptor::appleEventWithEventClass_eventID_targetDescriptor_returnID_transactionID(
        code(class),
        code(id),
        Some(&target),
        -1,
        0,
    );
    for (keyword, value) in params {
        event.setParamDescriptor_forKeyword(value, code(keyword));
    }
    // Waits for the reply and never lets Finder come forward to ask something.
    let options = NSAppleEventSendOptions::WaitForReply | NSAppleEventSendOptions::NeverInteract;
    let reply = event
        .sendEventWithOptions_timeout_error(options, TIMEOUT)
        .map_err(|problem| error(problem.code() as i32, problem.localizedDescription().to_string()))?;
    let number = reply.paramDescriptorForKeyword(code(b"errn")).map_or(0, |number| number.int32Value());
    if number != 0 {
        let message = reply.paramDescriptorForKeyword(code(b"errs")).and_then(|text| text.stringValue());
        return Err(error(number, message.map_or_else(|| format!("Finder error {number}"), |text| text.to_string())));
    }
    Ok(reply)
}

fn object(want: &[u8; 4], form: &[u8; 4], data: &Descriptor, container: &Descriptor) -> Answer<Retained<Descriptor>> {
    let record = Descriptor::recordDescriptor();
    record.setDescriptor_forKeyword(&Descriptor::descriptorWithTypeCode(code(want)), code(b"want"));
    record.setDescriptor_forKeyword(&Descriptor::descriptorWithEnumCode(code(form)), code(b"form"));
    record.setDescriptor_forKeyword(data, code(b"seld"));
    record.setDescriptor_forKeyword(container, code(b"from"));
    record.coerceToDescriptorType(code(b"obj ")).ok_or_else(|| failed("The Finder request could not be built"))
}

fn property(name: &[u8; 4], of: &Descriptor) -> Answer<Retained<Descriptor>> {
    object(b"prop", b"prop", &Descriptor::descriptorWithTypeCode(code(name)), of)
}

/// Finder windows in front to back order start at 1.
fn window_at(index: i32) -> Answer<Retained<Descriptor>> {
    object(b"brow", b"indx", &Descriptor::descriptorWithInt32(index), &Descriptor::nullDescriptor())
}

fn window_by_id(id: i32) -> Answer<Retained<Descriptor>> {
    object(b"brow", b"ID  ", &Descriptor::descriptorWithInt32(id), &Descriptor::nullDescriptor())
}

fn every_window() -> Answer<Retained<Descriptor>> {
    // `kAEAll` as an absolute position.
    let bytes = code(b"all ").to_ne_bytes();
    let all = unsafe {
        Descriptor::descriptorWithDescriptorType_bytes_length(code(b"abso"), bytes.as_ptr().cast(), bytes.len())
    }
    .ok_or_else(|| failed("The Finder request could not be built"))?;
    object(b"brow", b"indx", &all, &Descriptor::nullDescriptor())
}

fn get(what: &Descriptor, kind: Option<&[u8; 4]>) -> Answer<Retained<Descriptor>> {
    let kind = kind.map(|kind| Descriptor::descriptorWithTypeCode(code(kind)));
    let mut params = vec![(b"----", what)];
    if let Some(kind) = &kind {
        params.push((b"rtyp", kind));
    }
    send(b"core", b"getd", &params)?
        .paramDescriptorForKeyword(code(b"----"))
        .ok_or_else(|| failed("Finder sent no answer"))
}

fn set(what: &Descriptor, value: &Descriptor) -> Answer<()> {
    send(b"core", b"setd", &[(b"----", what), (b"data", value)]).map(drop)
}

fn path_of(item: &Descriptor) -> Option<PathBuf> {
    item.coerceToDescriptorType(code(b"furl"))?.fileURLValue()?.to_file_path()
}

/// The folder or file a specifier points at. Finder answers some properties with another specifier
/// even when an alias was asked for; its `URL` property then has the location.
fn location(what: &Descriptor) -> Answer<Option<PathBuf>> {
    let found = get(what, Some(b"alis"))?;
    if let Some(path) = path_of(&found) {
        return Ok(Some(path));
    }
    let item = if found.descriptorType() == code(b"obj ") { &*found } else { what };
    let url = get(&*property(b"pURL", item)?, None)?;
    Ok(url.stringValue().and_then(|url| NSURL::URLWithString(&url)).and_then(|url| url.to_file_path()))
}

fn alias(path: &Path) -> Answer<Retained<Descriptor>> {
    let url = NSURL::from_file_path(path).ok_or_else(|| failed(format!("{} is not a valid path", path.display())))?;
    let url = Descriptor::descriptorWithFileURL(&url);
    // Finder takes aliases everywhere, but file URLs only in some places.
    Ok(url.coerceToDescriptorType(code(b"alis")).unwrap_or(url))
}

pub fn window_count() -> Answer<usize> {
    autoreleasepool(|_| {
        let kind = Descriptor::descriptorWithTypeCode(code(b"brow"));
        let reply = send(b"core", b"cnte", &[(b"----", &Descriptor::nullDescriptor()), (b"kocl", &kind)])?;
        let count = reply.paramDescriptorForKeyword(code(b"----")).ok_or_else(|| failed("Finder sent no answer"))?;
        Ok(count.int32Value().max(0) as usize)
    })
}

/// The front Finder window, or `None` when there is none.
pub fn front_window() -> Answer<Option<Window>> {
    if window_count()? == 0 {
        return Ok(None);
    }
    autoreleasepool(|_| {
        let window = window_at(1)?;
        let id = get(&*property(b"ID  ", &window)?, None)?.int32Value();
        let folder = match location(&*property(b"fvtg", &window)?) {
            Ok(folder) => folder,
            Err(ScriptError::Failed { .. }) => None,
            Err(problem) => return Err(problem),
        };
        let view = View(get(&*property(b"pvew", &window)?, None)?.enumCodeValue());
        Ok(Some(Window { id, folder, view }))
    })
}

/// Ids of all Finder windows, front to back.
pub fn window_ids() -> Answer<Vec<i32>> {
    if window_count()? == 0 {
        return Ok(Vec::new());
    }
    autoreleasepool(|_| {
        let ids = get(&*property(b"ID  ", &*every_window()?)?, None)?;
        if ids.numberOfItems() == 0 {
            return Ok(vec![ids.int32Value()]);
        }
        Ok((1..=ids.numberOfItems()).filter_map(|index| Some(ids.descriptorAtIndex(index)?.int32Value())).collect())
    })
}

/// Opens a window on `folder`, or on the place the user chose for new windows.
pub fn new_window(folder: Option<&Path>) -> Answer<()> {
    autoreleasepool(|_| {
        let kind = Descriptor::descriptorWithTypeCode(code(b"brow"));
        let folder = folder.map(alias).transpose()?;
        let mut params = vec![(b"kocl", &*kind)];
        if let Some(folder) = &folder {
            params.push((b"to  ", folder));
        }
        send(b"core", b"crel", &params).map(drop)
    })
}

pub fn show_folder(window: i32, folder: &Path) -> Answer<()> {
    autoreleasepool(|_| set(&*property(b"fvtg", &*window_by_id(window)?)?, &*alias(folder)?))
}

pub fn set_view(window: i32, view: View) -> Answer<()> {
    autoreleasepool(|_| set(&*property(b"pvew", &*window_by_id(window)?)?, &Descriptor::descriptorWithEnumCode(view.0)))
}

pub fn close_windows() -> Answer<()> {
    if window_count()? == 0 {
        return Ok(());
    }
    autoreleasepool(|_| send(b"core", b"clos", &[(b"----", &*every_window()?)]).map(drop))
}

pub fn activate() -> Answer<()> {
    autoreleasepool(|_| send(b"misc", b"actv", &[]).map(drop))
}

/// Selected items in the front window or on the desktop.
pub fn selection() -> Answer<Vec<PathBuf>> {
    autoreleasepool(|_| {
        let picked = get(&*property(b"sele", &Descriptor::nullDescriptor())?, Some(b"alst"))?;
        if picked.numberOfItems() == 0 {
            return Ok(path_of(&picked).into_iter().collect());
        }
        Ok((1..=picked.numberOfItems()).filter_map(|index| path_of(&*picked.descriptorAtIndex(index)?)).collect())
    })
}

/// The folder where a new folder would appear: the front window, or the desktop.
pub fn insertion_folder() -> Answer<PathBuf> {
    autoreleasepool(|_| {
        location(&*property(b"pins", &Descriptor::nullDescriptor())?)?
            .ok_or_else(|| failed("Finder has no open folder"))
    })
}

/// Selects items without opening another window for a folder that is already shown.
pub fn select(paths: &[PathBuf]) -> Answer<()> {
    autoreleasepool(|_| {
        let list = Descriptor::listDescriptor();
        for path in paths {
            // Index 0 appends.
            list.insertDescriptor_atIndex(&*alias(path)?, 0);
        }
        set(&*property(b"sele", &Descriptor::nullDescriptor())?, &list)
    })
}

/// Option-double-clicks at a point, as on the resize handle of a column, and puts the pointer back.
pub fn option_double_click((x, y): (f64, f64)) {
    let back = synth::pointer();
    for clicks in 1..=2 {
        for kind in [CGEventType::LeftMouseDown, CGEventType::LeftMouseUp] {
            let Some(event) = CGEvent::new_mouse_event(None, kind, CGPoint { x, y }, CGMouseButton::Left) else {
                continue;
            };
            CGEvent::set_integer_value_field(Some(&event), CGEventField::EventSourceUserData, synth::MAGIC);
            CGEvent::set_integer_value_field(Some(&event), CGEventField::MouseEventClickState, clicks);
            CGEvent::set_flags(Some(&event), CGEventFlags::MaskAlternate);
            CGEvent::post(CGEventTapLocation::SessionEventTap, Some(&event));
            std::thread::sleep(Duration::from_millis(15));
        }
    }
    synth::move_pointer(back);
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: *const c_void;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> *mut c_void;
    fn TISGetInputSourceProperty(source: *mut c_void, key: *const c_void) -> *const c_void;
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(
        layout: *const c_void,
        key: u16,
        action: u16,
        modifiers: u32,
        keyboard: u32,
        options: u32,
        dead: *mut u32,
        capacity: usize,
        length: *mut usize,
        out: *mut u16,
    ) -> i32;
    fn CFDataGetBytePtr(data: *const c_void) -> *const u8;
    fn CFRelease(value: *const c_void);
    fn CFUserNotificationDisplayNotice(
        timeout: f64,
        flags: usize,
        icon: *const c_void,
        sound: *const c_void,
        localization: *const c_void,
        header: *const c_void,
        message: *const c_void,
        button: *const c_void,
    ) -> i32;
}

/// Which key types each letter together with Command in the current keyboard layout. Empty when
/// the layout has no key data.
pub fn command_keys() -> Result<HashMap<char, u16>> {
    main_thread::call(|| unsafe {
        let mut keys = HashMap::new();
        let source = TISCopyCurrentKeyboardLayoutInputSource();
        if source.is_null() {
            return keys;
        }
        let data = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData);
        if !data.is_null() {
            let layout = CFDataGetBytePtr(data).cast::<c_void>();
            for key in 0..=50u16 {
                let (mut dead, mut length, mut out) = (0u32, 0usize, [0u16; 4]);
                // Key down, Command held, dead keys off.
                let status = UCKeyTranslate(
                    layout,
                    key,
                    0,
                    1,
                    u32::from(LMGetKbdType()),
                    1,
                    &mut dead,
                    out.len(),
                    &mut length,
                    out.as_mut_ptr(),
                );
                if let (0, 1, Some(letter)) = (status, length, char::from_u32(u32::from(out[0]))) {
                    keys.entry(letter.to_ascii_lowercase()).or_insert(key);
                }
            }
        }
        CFRelease(source);
        keys
    })
}

/// Shows a small alert that waits for nobody.
pub fn notice(title: &str, message: &str) {
    let (title, message): (CFRetained<CFString>, CFRetained<CFString>) =
        (CFString::from_str(title), CFString::from_str(message));
    unsafe {
        CFUserNotificationDisplayNotice(
            0.0,
            2,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CFRetained::as_ptr(&title).as_ptr().cast(),
            CFRetained::as_ptr(&message).as_ptr().cast(),
            std::ptr::null(),
        )
    };
}

/// Shows a folder picker. `done` runs on the main thread, with `None` after Cancel.
pub fn pick_folder(message: &str, button: &str, done: impl FnOnce(Option<PathBuf>) + Send + 'static) {
    let (message, button) = (message.to_owned(), button.to_owned());
    main_thread::run(move || {
        let Some(main) = MainThreadMarker::new() else { return };
        let panel = NSOpenPanel::openPanel(main);
        panel.setCanChooseFiles(false);
        panel.setCanChooseDirectories(true);
        panel.setCanCreateDirectories(true);
        panel.setMessage(Some(&NSString::from_str(&message)));
        panel.setPrompt(Some(&NSString::from_str(&button)));
        let done = std::cell::Cell::new(Some(done));
        let shown = panel.clone();
        let handler = RcBlock::new(move |response: NSModalResponse| {
            let picked = (response == NSModalResponseOK).then(|| shown.URLs().firstObject()?.to_file_path()).flatten();
            if let Some(done) = done.take() {
                done(picked);
            }
        });
        #[allow(deprecated, reason = "cooperative activation is refused to a background app")]
        NSApplication::sharedApplication(main).activateIgnoringOtherApps(true);
        panel.beginWithCompletionHandler(&handler);
        panel.makeKeyAndOrderFront(None);
    });
}

/// Turns any image the system can read into PNG or JPEG bytes.
pub fn encode_image(data: &[u8], jpeg: bool) -> Result<Vec<u8>> {
    autoreleasepool(|_| {
        let image = NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(data))
            .ok_or_else(|| anyhow!("The image could not be read"))?;
        let quality = NSNumber::new_f64(0.9);
        let quality: &AnyObject = &quality;
        let properties = NSDictionary::from_slices(&[unsafe { NSImageCompressionFactor }], &[quality]);
        let kind = if jpeg { NSBitmapImageFileType::JPEG } else { NSBitmapImageFileType::PNG };
        let bytes = unsafe { image.representationUsingType_properties(kind, &properties) };
        Ok(bytes.ok_or_else(|| anyhow!("The image could not be converted"))?.to_vec())
    })
}

fn cocoa(problem: &NSError) -> anyhow::Error {
    anyhow!(problem.localizedDescription().to_string())
}

fn text(path: &Path) -> Result<Retained<NSString>> {
    Ok(NSString::from_str(path.to_str().with_context(|| format!("{} is not a valid path", path.display()))?))
}

/// Copies a file or a whole folder with its tags, dates and links. Fails when `to` exists.
pub fn copy_item(from: &Path, to: &Path) -> Result<()> {
    autoreleasepool(|_| {
        NSFileManager::defaultManager()
            .copyItemAtPath_toPath_error(&*text(from)?, &*text(to)?)
            .map_err(|problem| cocoa(&problem))
    })
}

pub fn trash_item(path: &Path) -> Result<()> {
    autoreleasepool(|_| {
        let url = NSURL::from_file_path(path).ok_or_else(|| anyhow!("{} is not a valid path", path.display()))?;
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&url, None)
            .map_err(|problem| cocoa(&problem))
    })
}

/// Renames within one volume and fails with `AlreadyExists` instead of replacing anything.
pub fn rename_exclusive(from: &Path, to: &Path) -> io::Result<()> {
    let raw = |path: &Path| CString::new(path.as_os_str().as_bytes()).map_err(io::Error::other);
    let (source, target) = (raw(from)?, raw(to)?);
    if unsafe { libc::renamex_np(source.as_ptr(), target.as_ptr(), libc::RENAME_EXCL) } == 0 {
        return Ok(());
    }
    let problem = io::Error::last_os_error();
    if problem.raw_os_error() != Some(libc::ENOTSUP) {
        return Err(problem);
    }
    // Some network and FAT volumes lack the exclusive rename.
    match to.symlink_metadata() {
        Ok(_) => Err(io::ErrorKind::AlreadyExists.into()),
        Err(missing) if missing.kind() == io::ErrorKind::NotFound => std::fs::rename(from, to),
        Err(problem) => Err(problem),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclusive_rename_keeps_what_is_there() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("nitfix-rename-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let (from, to) = (dir.join("a"), dir.join("b"));
        std::fs::write(&from, "new")?;
        std::fs::write(&to, "old")?;
        let problem = rename_exclusive(&from, &to).expect_err("must refuse");
        assert_eq!(problem.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read_to_string(&to)?, "old");
        std::fs::remove_file(&to)?;
        rename_exclusive(&from, &to)?;
        assert_eq!(std::fs::read_to_string(&to)?, "new");
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn images_convert_both_ways_and_junk_is_refused() -> Result<()> {
        // A 1 x 1 GIF.
        let gif = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\xff\x00\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;";
        assert!(encode_image(gif, false)?.starts_with(b"\x89PNG"));
        assert!(encode_image(gif, true)?.starts_with(b"\xff\xd8\xff"));
        assert!(encode_image(b"junk", false).is_err());
        Ok(())
    }
}
