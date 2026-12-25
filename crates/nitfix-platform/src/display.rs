//! Display brightness through the private DisplayServices framework.

use crate::private;
use anyhow::{Result, anyhow, bail};
use objc2_core_graphics::{CGDisplayIsBuiltin, CGGetActiveDisplayList};
use std::{
    ffi::{CStr, c_void},
    ptr::NonNull,
};

const LIBRARY: &CStr = c"/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices";

type CanChange = unsafe extern "C" fn(u32) -> i32;
type Get = unsafe extern "C" fn(u32, *mut f32) -> i32;
type Set = unsafe extern "C" fn(u32, f32) -> i32;

pub fn active() -> Vec<u32> {
    let mut ids = [0u32; 32];
    let mut count = 0;
    unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) };
    ids[..(count as usize).min(ids.len())].to_vec()
}

/// The display whose brightness macOS can set, the built-in one first.
fn adjustable() -> Result<u32> {
    let can_change = unsafe {
        std::mem::transmute::<NonNull<c_void>, CanChange>(private::symbol(
            Some(LIBRARY),
            c"DisplayServicesCanChangeBrightness",
        )?)
    };
    let mut displays = active();
    displays.sort_by_key(|id| !CGDisplayIsBuiltin(*id));
    displays
        .into_iter()
        .find(|id| unsafe { can_change(*id) } != 0)
        .ok_or_else(|| anyhow!("No display with adjustable brightness is connected"))
}

/// From 0 to 1.
pub fn brightness() -> Result<f32> {
    let display = adjustable()?;
    let get = unsafe {
        std::mem::transmute::<NonNull<c_void>, Get>(private::symbol(Some(LIBRARY), c"DisplayServicesGetBrightness")?)
    };
    let mut value = 0.0;
    match unsafe { get(display, &mut value) } {
        0 => Ok(value),
        status => bail!("The display brightness could not be read ({status})"),
    }
}

pub fn set_brightness(value: f32) -> Result<()> {
    let display = adjustable()?;
    let set = unsafe {
        std::mem::transmute::<NonNull<c_void>, Set>(private::symbol(Some(LIBRARY), c"DisplayServicesSetBrightness")?)
    };
    match unsafe { set(display, value.clamp(0.0, 1.0)) } {
        0 => Ok(()),
        status => bail!("The display brightness could not be set ({status})"),
    }
}
