//! The grayscale color filter from Accessibility settings.

use crate::private::symbol;
use anyhow::{Result, bail};
use std::{
    ffi::{CStr, c_void},
    mem::transmute,
    ptr::NonNull,
};

const UNIVERSAL_ACCESS: &CStr = c"/System/Library/PrivateFrameworks/UniversalAccess.framework/UniversalAccess";
const LAUNCHER: &CStr = c"/usr/lib/libUniversalAccess.dylib";
/// Asks for the daemon that applies display filters.
const DISPLAY_FILTER_SERVICE: i32 = 8;

pub fn grayscale() -> Result<bool> {
    let get = symbol(Some(UNIVERSAL_ACCESS), c"UAGrayscaleIsEnabled")?;
    let get = unsafe { transmute::<NonNull<c_void>, unsafe extern "C" fn() -> bool>(get) };
    Ok(unsafe { get() })
}

pub fn set_grayscale(on: bool) -> Result<()> {
    let set = symbol(Some(UNIVERSAL_ACCESS), c"UAGrayscaleSetEnabled")?;
    let start = symbol(Some(LAUNCHER), c"_UniversalAccessDStart")?;
    unsafe {
        transmute::<NonNull<c_void>, unsafe extern "C" fn(bool)>(set)(on);
        transmute::<NonNull<c_void>, unsafe extern "C" fn(i32)>(start)(DISPLAY_FILTER_SERVICE);
    }
    if grayscale()? != on {
        bail!("macOS did not change the color filter");
    }
    Ok(())
}
