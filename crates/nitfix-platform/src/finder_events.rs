//! Finder through in-process Apple events, which answer in milliseconds where `osascript` needs a
//! new process, and the keys that type letters with Command.
//! Everything that talks to Finder needs the Automation permission.

use crate::{main_thread, process::ScriptError};
use anyhow::Result;
use objc2::rc::{Retained, autoreleasepool};
use objc2_foundation::{NSAppleEventDescriptor as Descriptor, NSAppleEventSendOptions, NSString, NSURL};
use std::{
    collections::HashMap,
    ffi::c_void,
    path::{Path, PathBuf},
};

const FINDER: &str = "com.apple.finder";
const TIMEOUT: f64 = 3.0;

const fn code(text: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*text)
}

type Answer<T> = std::result::Result<T, ScriptError>;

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

fn property(name: &[u8; 4], of: &Descriptor) -> Answer<Retained<Descriptor>> {
    let record = Descriptor::recordDescriptor();
    record.setDescriptor_forKeyword(&Descriptor::descriptorWithTypeCode(code(b"prop")), code(b"want"));
    record.setDescriptor_forKeyword(&Descriptor::descriptorWithEnumCode(code(b"prop")), code(b"form"));
    record.setDescriptor_forKeyword(&Descriptor::descriptorWithTypeCode(code(name)), code(b"seld"));
    record.setDescriptor_forKeyword(of, code(b"from"));
    record.coerceToDescriptorType(code(b"obj ")).ok_or_else(|| failed("The Finder request could not be built"))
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
