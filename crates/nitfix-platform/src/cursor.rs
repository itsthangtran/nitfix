//! Hides, moves and freezes the pointer from the background.

use crate::{log, private, synth};
use anyhow::{Result, bail};
use objc2_core_foundation::{CFBoolean, CFString, CGPoint};
use objc2_core_graphics::{
    CGAssociateMouseAndMouseCursorPosition, CGDisplayBounds, CGDisplayHideCursor, CGDisplayShowCursor, CGError,
    CGMainDisplayID, CGWarpMouseCursorPosition,
};
use std::{ffi::c_void, ptr::NonNull, sync::Mutex};

/// Who wants the pointer hidden. It shows again when nobody does.
static OWNERS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

/// Without this property macOS ignores a background app that hides the pointer.
fn allow_background() -> Result<()> {
    type Connection = unsafe extern "C" fn() -> i32;
    type SetProperty = unsafe extern "C" fn(i32, i32, *const CFString, *const c_void) -> i32;
    let connection =
        unsafe { std::mem::transmute::<NonNull<c_void>, Connection>(private::symbol(None, c"CGSMainConnectionID")?) };
    let set = unsafe {
        std::mem::transmute::<NonNull<c_void>, SetProperty>(private::symbol(None, c"CGSSetConnectionProperty")?)
    };
    let key = CFString::from_static_str("SetsCursorInBackground");
    let status = unsafe {
        let id = connection();
        set(id, id, &*key, (&raw const *CFBoolean::new(true)).cast())
    };
    if status != 0 {
        bail!("macOS does not let Nitfix hide the pointer ({status})");
    }
    Ok(())
}

pub fn hide(owner: &'static str) -> Result<()> {
    let Ok(mut owners) = OWNERS.lock() else { bail!("The pointer is not available") };
    if owners.contains(&owner) {
        return Ok(());
    }
    if owners.is_empty() {
        allow_background()?;
        let status = CGDisplayHideCursor(CGMainDisplayID());
        if status != CGError::Success {
            bail!("The pointer could not be hidden ({})", status.0);
        }
    }
    owners.push(owner);
    Ok(())
}

pub fn show(owner: &'static str) {
    let Ok(mut owners) = OWNERS.lock() else { return };
    let before = owners.len();
    owners.retain(|other| *other != owner);
    if before > 0 && owners.is_empty() {
        CGDisplayShowCursor(CGMainDisplayID());
    }
}

/// True while any feature hides the pointer.
pub fn hidden() -> bool {
    OWNERS.lock().is_ok_and(|owners| !owners.is_empty())
}

/// Puts the pointer somewhere without the usual pause in mouse movement.
pub fn warp((x, y): (f64, f64)) {
    let status = CGWarpMouseCursorPosition(CGPoint { x, y });
    if status != CGError::Success {
        log::error(format_args!("moving the pointer failed ({})", status.0));
    }
    CGAssociateMouseAndMouseCursorPosition(true);
}

/// Moves the pointer to the middle of the display with the menu bar and tells the app there.
pub fn center() {
    let bounds = CGDisplayBounds(CGMainDisplayID());
    let middle = (bounds.origin.x + bounds.size.width / 2.0, bounds.origin.y + bounds.size.height / 2.0);
    warp(middle);
    synth::move_pointer(middle);
}

/// Mouse movement does not move the pointer until dropped, or until the process ends.
pub struct Frozen(());

pub fn freeze() -> Frozen {
    CGAssociateMouseAndMouseCursorPosition(false);
    Frozen(())
}

impl Drop for Frozen {
    fn drop(&mut self) {
        CGAssociateMouseAndMouseCursorPosition(true);
    }
}
