//! Privacy: resetting an app's permissions, and whether anything is recording right now.

use crate::{process, spaces};
use anyhow::Result;
use objc2_core_foundation::{CFRetained, CFString};
use std::{
    ffi::{CStr, c_void},
    ptr::{self, NonNull},
    time::Duration,
};

/// Forgets every privacy decision about the app, so it has to ask again. Local Network access is
/// kept by another system service and stays.
pub fn reset(bundle: &str) -> Result<()> {
    process::run("/usr/bin/tccutil", &["reset", "All", bundle], Duration::from_secs(10)).map(drop)
}

#[repr(C)]
struct Address {
    selector: u32,
    scope: u32,
    element: u32,
}

impl Address {
    const fn new(selector: &[u8; 4], scope: &[u8; 4], element: u32) -> Self {
        Self { selector: u32::from_be_bytes(*selector), scope: u32::from_be_bytes(*scope), element }
    }
}

type GetSize = unsafe extern "C" fn(u32, *const Address, u32, *const c_void, *mut u32) -> i32;
type GetAudio = unsafe extern "C" fn(u32, *const Address, u32, *const c_void, *mut u32, *mut c_void) -> i32;
type GetVideo = unsafe extern "C" fn(u32, *const Address, u32, *const c_void, u32, *mut u32, *mut c_void) -> i32;

const CORE_AUDIO: &CStr = c"/System/Library/Frameworks/CoreAudio.framework/CoreAudio";
const CORE_MEDIA_IO: &CStr = c"/System/Library/Frameworks/CoreMediaIO.framework/CoreMediaIO";
const SYSTEM: u32 = 1;
const ANY_ELEMENT: u32 = u32::MAX;

/// Object ids behind a list property.
fn objects(size: GetSize, address: &Address, read: impl Fn(u32, *mut u32, *mut c_void) -> i32) -> Vec<u32> {
    let mut bytes = 0;
    if unsafe { size(SYSTEM, address, 0, ptr::null(), &mut bytes) } != 0 {
        return Vec::new();
    }
    let mut ids = vec![0u32; bytes as usize / 4];
    if read(bytes, &mut bytes, ids.as_mut_ptr().cast()) != 0 {
        return Vec::new();
    }
    ids.truncate(bytes as usize / 4);
    ids
}

/// Whether any app uses any camera.
pub fn camera_in_use() -> Result<bool> {
    let size: GetSize = unsafe { spaces::function(Some(CORE_MEDIA_IO), c"CMIOObjectGetPropertyDataSize")? };
    let get: GetVideo = unsafe { spaces::function(Some(CORE_MEDIA_IO), c"CMIOObjectGetPropertyData")? };
    let list = Address::new(b"dev#", b"glob", 0);
    let running = Address::new(b"gone", b"****", ANY_ELEMENT);
    let cameras =
        objects(size, &list, |room, used, out| unsafe { get(SYSTEM, &list, 0, ptr::null(), room, used, out) });
    Ok(cameras.into_iter().any(|camera| {
        let (mut on, mut used) = (0u32, 0);
        unsafe { get(camera, &running, 0, ptr::null(), 4, &mut used, (&raw mut on).cast()) == 0 && on != 0 }
    }))
}

/// Bundle ids of the processes that record audio now. Helpers have their own, usually with the
/// app's id in front.
pub fn microphone_users() -> Result<Vec<String>> {
    let size: GetSize = unsafe { spaces::function(Some(CORE_AUDIO), c"AudioObjectGetPropertyDataSize")? };
    let get: GetAudio = unsafe { spaces::function(Some(CORE_AUDIO), c"AudioObjectGetPropertyData")? };
    let list = Address::new(b"prs#", b"glob", 0);
    let recording = Address::new(b"piri", b"glob", 0);
    let bundle = Address::new(b"pbid", b"glob", 0);
    let processes = objects(size, &list, |_, used, out| unsafe { get(SYSTEM, &list, 0, ptr::null(), used, out) });
    Ok(processes
        .into_iter()
        .filter(|process| {
            let (mut on, mut room) = (0u32, 4);
            unsafe { get(*process, &recording, 0, ptr::null(), &mut room, (&raw mut on).cast()) == 0 && on != 0 }
        })
        .filter_map(|process| {
            let mut name: *mut CFString = ptr::null_mut();
            let mut room = size_of::<*mut CFString>() as u32;
            let status = unsafe { get(process, &bundle, 0, ptr::null(), &mut room, (&raw mut name).cast()) };
            let name = NonNull::new(name).filter(|_| status == 0)?;
            Some(unsafe { CFRetained::from_raw(name) }.to_string())
        })
        .collect())
}

/// Whether any app records or shares the screen.
pub fn screen_captured() -> Result<bool> {
    const SKYLIGHT: &CStr = c"/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight";
    let present: unsafe extern "C" fn() -> u8 =
        unsafe { spaces::function(Some(SKYLIGHT), c"SLSIsScreenWatcherPresent")? };
    Ok(unsafe { present() } != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_recording_check_answers_on_this_system() -> Result<()> {
        camera_in_use()?;
        microphone_users()?;
        screen_captured()?;
        Ok(())
    }
}
