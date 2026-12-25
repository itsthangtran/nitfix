//! Dark mode and menu bar hiding, the way System Settings changes them.

use crate::{defaults, defaults::Domain, private::symbol};
use anyhow::{Result, bail};
use objc2::{rc::Retained, rc::autoreleasepool};
use objc2_foundation::NSString;
use serde_json::{Value, json};
use std::{
    ffi::{CStr, c_void},
    mem::transmute,
    ptr::NonNull,
};

const SKYLIGHT: &CStr = c"/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight";
const HIDE_KEY: &str = "_HIHideMenuBar";

pub fn dark_mode() -> Result<bool> {
    let get = symbol(Some(SKYLIGHT), c"SLSGetAppearanceThemeLegacy")?;
    let get = unsafe { transmute::<NonNull<c_void>, unsafe extern "C" fn() -> i32>(get) };
    Ok(unsafe { get() } != 0)
}

pub fn set_dark_mode(on: bool) -> Result<()> {
    let set = symbol(Some(SKYLIGHT), c"SLSSetAppearanceThemeLegacy")?;
    let set = unsafe { transmute::<NonNull<c_void>, unsafe extern "C" fn(bool)>(set) };
    unsafe { set(on) };
    if dark_mode()? != on {
        bail!("macOS did not change the appearance");
    }
    Ok(())
}

/// Whether the menu bar hides on the desktop. Full screen apps have their own setting.
pub fn menu_bar_hides() -> Result<bool> {
    Ok(Domain::global().read(HIDE_KEY)?.is_some_and(|value| truthy(&value)))
}

pub fn set_menu_bar_hides(on: bool) -> Result<()> {
    let connection = symbol(Some(SKYLIGHT), c"SLSMainConnectionID")?;
    let set = symbol(Some(SKYLIGHT), c"SLSSetMenuBarAutohideEnabled")?;
    let (connection, set) = unsafe {
        (
            transmute::<NonNull<c_void>, unsafe extern "C" fn() -> i32>(connection),
            transmute::<NonNull<c_void>, unsafe extern "C" fn(i32, bool) -> i32>(set),
        )
    };
    Domain::global().write(HIDE_KEY, Some(&json!(on)))?;
    let status = unsafe { set(connection(), on) };
    if status != 0 {
        bail!("macOS did not change the menu bar ({status})");
    }
    defaults::notify("AppleInterfaceMenuBarHidingChangedNotification");
    Ok(())
}

/// Whether AppKit takes the accent color from this Mac's case, as on an iMac. Also true while
/// this process simulates one.
pub fn has_case_accent() -> bool {
    let Ok(name) = symbol(None, c"NSUserAccentColorGetHardwareAccentColorName") else { return false };
    let name = unsafe { transmute::<NonNull<c_void>, unsafe extern "C" fn() -> *mut NSString>(name) };
    autoreleasepool(|_| unsafe { Retained::retain_autoreleased(name()) }.is_some())
}

fn truthy(value: &Value) -> bool {
    value.as_bool().unwrap_or_else(|| value.as_i64().is_some_and(|number| number != 0))
}
