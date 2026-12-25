//! macOS's own keyboard shortcuts, and signs of which apps react to a key press.

use crate::{private, tap};
use anyhow::Result;
use nitfix_core::{Key, Mods, settings::Hotkey};
use objc2_core_graphics::{CGEventFlags, CGEventTapInformation, CGEventType, CGGetEventTapList};
use std::{ffi::c_void, ptr::NonNull};

/// Highest identifier macOS 27 uses, with room for later ones.
const COUNT: i32 = 400;
const NO_KEY: u16 = u16::MAX;
pub const SPOTLIGHT: i32 = 64;

type Value = unsafe extern "C" fn(i32, *mut u16, *mut u16, *mut u32) -> i32;
type IsEnabled = unsafe extern "C" fn(i32) -> bool;

struct Api {
    value: Value,
    is_enabled: IsEnabled,
}

fn api() -> Result<Api> {
    unsafe {
        Ok(Api {
            value: std::mem::transmute::<NonNull<c_void>, Value>(private::symbol(None, c"CGSGetSymbolicHotKeyValue")?),
            is_enabled: std::mem::transmute::<NonNull<c_void>, IsEnabled>(private::symbol(
                None,
                c"CGSIsSymbolicHotKeyEnabled",
            )?),
        })
    }
}

impl Api {
    fn get(&self, id: i32) -> Option<Hotkey> {
        let (mut character, mut key, mut mods) = (0, 0, 0);
        if unsafe { (self.value)(id, &mut character, &mut key, &mut mods) } != 0
            || key == NO_KEY
            || !unsafe { (self.is_enabled)(id) }
        {
            return None;
        }
        Some(hotkey(key, mods))
    }
}

/// The table marks F keys and arrows with fn although the user does not hold it.
fn hotkey(key: u16, flags: u32) -> Hotkey {
    let mods = tap::decode_mods(CGEventFlags(u64::from(flags)));
    let key = Key(key);
    Hotkey { key, mods: if tap::implies_function(key) { Mods { function: false, ..mods } } else { mods } }
}

/// The current keys of one shortcut, or `None` when it is off or has no key.
pub fn get(id: i32) -> Result<Option<Hotkey>> {
    Ok(api()?.get(id))
}

/// Every shortcut that is on, with its identifier.
pub fn enabled() -> Result<Vec<(i32, Hotkey)>> {
    let api = api()?;
    Ok((0..COUNT).filter_map(|id| Some((id, api.get(id)?))).collect())
}

/// Processes whose event tap gets key presses, without this one.
pub fn key_listeners() -> Vec<i32> {
    let mut count = 0;
    unsafe { CGGetEventTapList(0, std::ptr::null_mut(), &mut count) };
    let mut taps: Vec<CGEventTapInformation> = Vec::with_capacity(count as usize);
    unsafe {
        CGGetEventTapList(count, taps.as_mut_ptr(), &mut count);
        taps.set_len((count as usize).min(taps.capacity()));
    }
    let mut owners: Vec<i32> = taps
        .iter()
        .filter(|tap| tap.enabled && tap.eventsOfInterest & (1 << CGEventType::KeyDown.0) != 0)
        .map(|tap| tap.tappingProcess)
        .filter(|pid| *pid != std::process::id() as i32)
        .collect();
    owners.sort_unstable();
    owners.dedup();
    owners
}

/// How many messages a process of this user has received since it started. A process that owns a
/// pressed shortcut always receives some.
pub fn messages(pid: i32) -> Option<i32> {
    let mut info = std::mem::MaybeUninit::<libc::proc_taskinfo>::uninit();
    let size = size_of::<libc::proc_taskinfo>() as i32;
    let read = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTASKINFO, 0, info.as_mut_ptr().cast(), size) };
    (read == size).then(|| unsafe { info.assume_init() }.pti_messages_received)
}

/// Executable of a process, also for one that is not an app.
pub fn executable(pid: i32) -> Option<String> {
    let mut path = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let length = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
    let path = path.get(..usize::try_from(length).ok()?)?;
    (!path.is_empty()).then(|| String::from_utf8_lossy(path).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_and_f_keys_do_not_need_fn() {
        let control = Mods { control: true, ..Mods::default() };
        assert_eq!(hotkey(123, 0x84_0000), Hotkey { key: Key(123), mods: control });
        assert!(hotkey(12, 0x80_0000).mods.function);
    }

    #[test]
    fn a_process_receives_messages() {
        assert!(messages(std::process::id() as i32).is_some());
        assert!(executable(std::process::id() as i32).is_some_and(|path| path.contains("nitfix")));
    }
}
