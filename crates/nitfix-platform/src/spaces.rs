//! Spaces and the app in front, straight from the window server.

use crate::{cf, private};
use anyhow::{Context, Result, anyhow, bail};
use objc2_core_foundation::{CFArray, CFNumber, CFRetained};
use serde_json::Value;
use std::{ffi::CStr, mem, ptr::NonNull};

const SKYLIGHT: &CStr = c"/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight";

/// `ProcessSerialNumber`
type Serial = [u32; 2];

/// # Safety
/// `T` must be the function pointer type of the symbol.
pub(crate) unsafe fn function<T: Copy>(library: Option<&CStr>, name: &CStr) -> Result<T> {
    const { assert!(size_of::<T>() == size_of::<usize>()) };
    let address = private::symbol(library, name)?;
    Ok(unsafe { mem::transmute_copy(&address) })
}

pub(crate) fn connection() -> Result<i32> {
    let main: unsafe extern "C" fn() -> i32 = unsafe { function(Some(SKYLIGHT), c"SLSMainConnectionID")? };
    Ok(unsafe { main() })
}

/// Calls `handler` with the event number each time the window server reports `event`.
pub(crate) fn on_server_event(
    event: u32,
    handler: unsafe extern "C" fn(u32, *mut std::ffi::c_void, usize, *mut std::ffi::c_void),
) -> Result<()> {
    type Handler = unsafe extern "C" fn(u32, *mut std::ffi::c_void, usize, *mut std::ffi::c_void);
    type Register = unsafe extern "C" fn(i32, Handler, u32, *mut std::ffi::c_void) -> i32;
    let register: Register = unsafe { function(Some(SKYLIGHT), c"SLSRegisterConnectionNotifyProc")? };
    match unsafe { register(connection()?, handler, event, std::ptr::null_mut()) } {
        0 => Ok(()),
        code => bail!("The window server refused event {event} ({code})"),
    }
}

/// The Space that each display shows now.
pub fn current() -> Result<Vec<u64>> {
    let copy: unsafe extern "C" fn(i32) -> *mut CFArray =
        unsafe { function(Some(SKYLIGHT), c"SLSCopyManagedDisplaySpaces")? };
    let list = NonNull::new(unsafe { copy(connection()?) }).ok_or_else(|| anyhow!("Spaces are not available"))?;
    let list: CFRetained<CFArray> = unsafe { CFRetained::from_raw(list) };
    parse_current(&cf::to_json(&list)?).context("The list of Spaces has an unknown format")
}

fn parse_current(displays: &Value) -> Option<Vec<u64>> {
    displays.as_array()?.iter().map(|display| display.get("Current Space")?.get("ManagedSpaceID")?.as_u64()).collect()
}

/// The Spaces a window belongs to. Minimized windows and windows of hidden apps keep theirs, and so
/// do closed windows that their app holds on to. Released windows and helpers have none.
pub fn of_window(window: u32) -> Result<Vec<u64>> {
    const ALL_SPACES: i32 = 7;
    let copy: unsafe extern "C" fn(i32, i32, *const CFArray) -> *mut CFArray =
        unsafe { function(Some(SKYLIGHT), c"SLSCopySpacesForWindows")? };
    let windows = CFArray::from_retained_objects(&[CFNumber::new_i64(i64::from(window))]);
    let spaces = unsafe { copy(connection()?, ALL_SPACES, windows.as_opaque()) };
    let Some(spaces) = NonNull::new(spaces) else { return Ok(Vec::new()) };
    let spaces: CFRetained<CFArray> = unsafe { CFRetained::from_raw(spaces) };
    let spaces = cf::to_json(&spaces)?;
    Ok(spaces.as_array().into_iter().flatten().filter_map(|space| space.as_u64()).collect())
}

/// The process in front, straight from the window server.
pub(crate) fn front_pid() -> Result<i32> {
    let front: unsafe extern "C" fn(*mut Serial) -> i32 = unsafe { function(None, c"GetFrontProcess")? };
    let pid_of: unsafe extern "C" fn(*const Serial, *mut i32) -> i32 = unsafe { function(None, c"GetProcessPID")? };
    let (mut serial, mut pid): (Serial, i32) = ([0; 2], 0);
    if unsafe { front(&mut serial) } != 0 || unsafe { pid_of(&serial, &mut pid) } != 0 {
        bail!("No app is in front");
    }
    Ok(pid)
}

/// Whether the app is hidden, straight from the system.
pub(crate) fn is_hidden(pid: i32) -> Result<bool> {
    let visible: unsafe extern "C" fn(*const Serial) -> u8 = unsafe { function(None, c"IsProcessVisible")? };
    Ok(unsafe { visible(&serial_of(pid)?) } == 0)
}

fn serial_of(pid: i32) -> Result<Serial> {
    let find: unsafe extern "C" fn(i32, *mut Serial) -> i32 = unsafe { function(None, c"GetProcessForPID")? };
    let mut serial = [0; 2];
    if unsafe { find(pid, &mut serial) } != 0 {
        bail!("The app is no longer running");
    }
    Ok(serial)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_display_tells_its_current_space() {
        let display =
            |id| json!({"Current Space": {"ManagedSpaceID": id, "type": 0}, "Spaces": [{"ManagedSpaceID": 1}]});
        assert_eq!(parse_current(&json!([display(17), display(4)])), Some(vec![17, 4]));
        assert_eq!(parse_current(&json!([{"Spaces": []}])), None);
    }
}
