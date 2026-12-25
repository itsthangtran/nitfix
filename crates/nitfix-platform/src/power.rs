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

pub fn keep_awake(display_on: bool) -> Result<Awake> {
    let kind = CFString::from_static_str(if display_on {
        "PreventUserIdleDisplaySleep"
    } else {
        "PreventUserIdleSystemSleep"
    });
    let name = CFString::from_static_str("Nitfix keeps this Mac awake");
    let mut id = 0;
    match unsafe { IOPMAssertionCreateWithName(&*kind, LEVEL_ON, &*name, &mut id) } {
        0 => Ok(Awake(id)),
        status => bail!("macOS refused to stay awake ({status})"),
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        unsafe { IOPMAssertionRelease(self.0) };
    }
}
