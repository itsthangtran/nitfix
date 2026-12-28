//! Keeps the Mac from sleeping when idle. Closing the lid still sleeps.

use anyhow::{Result, bail};
use objc2_core_foundation::CFString;

const LEVEL_ON: u32 = 255;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPMAssertionCreateWithName(kind: *const CFString, level: u32, name: *const CFString, id: *mut u32) -> i32;
    fn IOPMAssertionRelease(id: u32) -> i32;
}

/// Awake until dropped, or until the process ends in any way.
#[derive(Debug)]
pub struct Awake(u32);

/// The display stays on too.
pub fn keep_awake() -> Result<Awake> {
    let kind = CFString::from_static_str("PreventUserIdleDisplaySleep");
    let name = CFString::from_static_str("Nitfix keeps this Mac awake");
    let mut id = 0;
    // SAFETY: Declared above as in IOPMLib.h. Both strings live through the call, and `id` is the
    // `u32` it fills.
    match unsafe { IOPMAssertionCreateWithName(&*kind, LEVEL_ON, &*name, &mut id) } {
        0 => Ok(Awake(id)),
        status => bail!("macOS refused to stay awake ({status})"),
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        // SAFETY: The id is from an assertion that was made, and its only owner is being dropped, so it
        // is released once.
        unsafe { IOPMAssertionRelease(self.0) };
    }
}
