//! Key codes of letters in the current keyboard layout, so Command+Q means the key labelled Q.

use crate::{main_thread, spaces};
use nitfix_core::Key;
use objc2_core_foundation::{CFData, CFRetained, CFString, CFType};
use std::{
    ffi::CStr,
    ptr::NonNull,
    sync::atomic::{AtomicU16, Ordering},
};

const CARBON: &CStr = c"/System/Library/Frameworks/Carbon.framework/Carbon";

/// US layout, which is also the answer until [`refresh`] ran.
static CODES: [AtomicU16; 26] = {
    const US: [u16; 26] =
        [0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16, 6];
    let mut codes = [const { AtomicU16::new(0) }; 26];
    let mut index = 0;
    while index < codes.len() {
        codes[index] = AtomicU16::new(US[index]);
        index += 1;
    }
    codes
};

/// The key that types `letter` (`a` to `z`) together with Command.
pub fn letter(letter: char) -> Key {
    let index = (letter as usize).wrapping_sub('a' as usize);
    Key(CODES.get(index).map_or(u16::MAX, |code| code.load(Ordering::Relaxed)))
}

/// Reads the current layout. Returns at once; call it when an app becomes active, which is also
/// when macOS switches layouts by itself.
pub fn refresh() {
    main_thread::run(|| {
        let Some(found) = read() else { return };
        for (code, found) in CODES.iter().zip(found) {
            if let Some(found) = found {
                code.store(found, Ordering::Relaxed);
            }
        }
    });
}

fn read() -> Option<[Option<u16>; 26]> {
    const COMMAND: u32 = 1;
    const NO_DEAD_KEYS: u32 = 1;
    type CopySource = unsafe extern "C" fn() -> *mut CFType;
    type Property = unsafe extern "C" fn(*const CFType, *const CFString) -> *const CFData;
    type Translate =
        unsafe extern "C" fn(*const u8, u16, u16, u32, u32, u32, *mut u32, usize, *mut usize, *mut u16) -> i32;
    type KeyboardType = unsafe extern "C" fn() -> u8;
    // SAFETY: this is the signature in TextInputSources.h.
    let copy_source: CopySource =
        unsafe { spaces::function(Some(CARBON), c"TISCopyCurrentKeyboardLayoutInputSource") }.ok()?;
    // SAFETY: this is the signature in TextInputSources.h.
    let property: Property = unsafe { spaces::function(Some(CARBON), c"TISGetInputSourceProperty") }.ok()?;
    // SAFETY: the symbol is a constant, so its address is a pointer to a `CFStringRef`.
    let layout_key: *const *const CFString =
        unsafe { spaces::function(Some(CARBON), c"kTISPropertyUnicodeKeyLayoutData") }.ok()?;
    // SAFETY: this is the signature in UnicodeUtilities.h.
    let translate: Translate = unsafe { spaces::function(Some(CARBON), c"UCKeyTranslate") }.ok()?;
    // SAFETY: this is the signature in Events.h.
    let keyboard: KeyboardType = unsafe { spaces::function(Some(CARBON), c"LMGetKbdType") }.ok()?;

    // SAFETY: input sources belong to the main thread, and `refresh` runs this there.
    let source = NonNull::new(unsafe { copy_source() })?;
    // SAFETY: input sources are CF objects, and a copied one is ours to release.
    let source = unsafe { CFRetained::from_raw(source) };
    // SAFETY: `source` is alive and Carbon stays loaded, so the key is too. The source owns the data and outlives
    // `layout`.
    let layout = unsafe { property(&*source, *layout_key).as_ref() }?;
    // SAFETY: it takes nothing and only reads which keyboard was used last.
    let keyboard = u32::from(unsafe { keyboard() });
    let mut found = [None; 26];
    for code in 0..50u16 {
        let (mut dead, mut length, mut text) = (0, 0, [0u16; 4]);
        // SAFETY: `layout` holds the key data of a layout, and the text buffer is as long as the call is told.
        let status = unsafe {
            translate(
                layout.byte_ptr(),
                code,
                3,
                COMMAND,
                keyboard,
                NO_DEAD_KEYS,
                &mut dead,
                text.len(),
                &mut length,
                text.as_mut_ptr(),
            )
        };
        let index = usize::from(text[0]).wrapping_sub('a' as usize);
        if status == 0 && length == 1 && index < found.len() {
            found[index].get_or_insert(code);
        }
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_have_a_key_and_other_characters_do_not() {
        assert_eq!((letter('q'), letter('w'), letter('z')), (Key(12), Key(13), Key(6)));
        assert_eq!(letter('?'), Key(u16::MAX));
        assert_eq!(letter('A'), Key(u16::MAX));
    }
}
