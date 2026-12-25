//! Key codes of letters in the current keyboard layout, so Command+Q means the key labelled Q.

use crate::{main_thread, spaces};
use nitfix_core::Key;
use objc2_core_foundation::{CFData, CFRetained, CFString};
use std::{
    ffi::{CStr, c_void},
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
    type Translate =
        unsafe extern "C" fn(*const u8, u16, u16, u32, u32, u32, *mut u32, usize, *mut usize, *mut u16) -> i32;
    type KeyboardType = unsafe extern "C" fn() -> u8;
    unsafe {
        let source: unsafe extern "C" fn() -> *mut c_void =
            spaces::function(Some(CARBON), c"TISCopyCurrentKeyboardLayoutInputSource").ok()?;
        let property: unsafe extern "C" fn(*mut c_void, *const CFString) -> *const CFData =
            spaces::function(Some(CARBON), c"TISGetInputSourceProperty").ok()?;
        let layout_key: *const *const CFString =
            spaces::function(Some(CARBON), c"kTISPropertyUnicodeKeyLayoutData").ok()?;
        let translate: Translate = spaces::function(Some(CARBON), c"UCKeyTranslate").ok()?;
        let keyboard: KeyboardType = spaces::function(Some(CARBON), c"LMGetKbdType").ok()?;
        // Input sources are plain CF objects.
        let source: CFRetained<objc2_core_foundation::CFType> = CFRetained::from_raw(NonNull::new(source())?.cast());
        let layout = property(CFRetained::as_ptr(&source).as_ptr().cast(), *layout_key).as_ref()?;
        let mut found = [None; 26];
        for code in 0..50u16 {
            let (mut dead, mut length, mut text) = (0, 0, [0u16; 4]);
            let status = translate(
                layout.byte_ptr(),
                code,
                3,
                COMMAND,
                u32::from(keyboard()),
                NO_DEAD_KEYS,
                &mut dead,
                text.len(),
                &mut length,
                text.as_mut_ptr(),
            );
            let index = usize::from(text[0]).wrapping_sub('a' as usize);
            if status == 0 && length == 1 && index < found.len() {
                found[index].get_or_insert(code);
            }
        }
        Some(found)
    }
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
