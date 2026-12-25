//! Keyboard hardware settings: key remaps, the Caps Lock delay and the keyboard backlight.

use crate::{cf, private, tap};
use anyhow::{Result, anyhow, bail};
use nitfix_core::Mods;
use objc2::{msg_send, rc::Retained, runtime::AnyClass, runtime::AnyObject};
use objc2_core_foundation::{CFRetained, CFString, CFType};
use objc2_core_graphics::{CGEventSource, CGEventSourceStateID};
use objc2_foundation::{NSArray, NSNumber};
use serde_json::{Value, json};
use std::{
    ffi::{CStr, c_char, c_void},
    ptr::NonNull,
};

/// HID usages as `hidutil` writes them: page 7 in the high word.
pub const CAPS_LOCK: u64 = 0x7_0000_0039;
pub const F18: u64 = 0x7_0000_006D;

const MAPPINGS: &str = "UserKeyMapping";
const SOURCE: &str = "HIDKeyboardModifierMappingSrc";
const TARGET: &str = "HIDKeyboardModifierMappingDst";
const CAPS_LOCK_STATE: i32 = 1;
const PARAM_CONNECT: u32 = 1;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOHIDEventSystemClientCreateSimpleClient(allocator: *const c_void) -> *mut CFType;
    fn IOHIDEventSystemClientCopyProperty(client: *const CFType, key: *const CFString) -> *mut CFType;
    fn IOHIDEventSystemClientSetProperty(client: *const CFType, key: *const CFString, value: *const CFType) -> u8;
    fn IOServiceMatching(name: *const c_char) -> *mut c_void;
    fn IOServiceGetMatchingService(port: u32, matching: *mut c_void) -> u32;
    fn IOServiceOpen(service: u32, task: u32, kind: u32, connect: *mut u32) -> i32;
    fn IOServiceClose(connect: u32) -> i32;
    fn IOObjectRelease(object: u32) -> i32;
    fn IOHIDSetModifierLockState(connect: u32, selector: i32, state: bool) -> i32;
}

unsafe extern "C" {
    static mach_task_self_: u32;
}

/// One key acting as another, for every keyboard until restart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mapping {
    pub from: u64,
    pub to: u64,
}

fn client() -> Result<CFRetained<CFType>> {
    let raw = unsafe { IOHIDEventSystemClientCreateSimpleClient(std::ptr::null()) };
    NonNull::new(raw)
        .map(|raw| unsafe { CFRetained::from_raw(raw) })
        .ok_or_else(|| anyhow!("Keyboard settings are not available"))
}

fn set_property(key: &str, value: &Value) -> Result<()> {
    let value = cf::from_json(value)?;
    if unsafe { IOHIDEventSystemClientSetProperty(&*client()?, &*CFString::from_str(key), &*value) } == 0 {
        bail!("macOS refused the keyboard setting {key}");
    }
    Ok(())
}

/// The remaps set by this app and by `hidutil`. Remaps made in System Settings are not included.
pub fn mappings() -> Result<Vec<Mapping>> {
    let raw = unsafe { IOHIDEventSystemClientCopyProperty(&*client()?, &*CFString::from_str(MAPPINGS)) };
    let Some(raw) = NonNull::new(raw) else { return Ok(Vec::new()) };
    Ok(parse(&cf::to_json(&*unsafe { CFRetained::from_raw(raw) })?))
}

fn parse(value: &Value) -> Vec<Mapping> {
    let pair = |entry: &Value| Some(Mapping { from: entry.get(SOURCE)?.as_u64()?, to: entry.get(TARGET)?.as_u64()? });
    value.as_array().into_iter().flatten().filter_map(pair).collect()
}

/// Replaces every remap at once.
pub fn set_mappings(mappings: &[Mapping]) -> Result<()> {
    set_property(MAPPINGS, &mappings.iter().map(|map| json!({ SOURCE: map.from, TARGET: map.to })).collect())
}

/// Makes Caps Lock react at once. macOS forgets this at restart.
pub fn remove_caps_lock_delay() -> Result<()> {
    set_property("CapsLockDelayOverride", &json!(0))
}

/// Turns the Caps Lock light and state off, for when the key can no longer do it.
pub fn release_caps_lock() -> Result<()> {
    unsafe {
        let service = IOServiceGetMatchingService(0, IOServiceMatching(c"IOHIDSystem".as_ptr()));
        if service == 0 {
            bail!("The keyboard system is not available");
        }
        let mut connect = 0;
        let opened = IOServiceOpen(service, mach_task_self_, PARAM_CONNECT, &mut connect);
        IOObjectRelease(service);
        if opened != 0 {
            bail!("The keyboard system did not open ({opened})");
        }
        let status = IOHIDSetModifierLockState(connect, CAPS_LOCK_STATE, false);
        IOServiceClose(connect);
        if status != 0 {
            bail!("Caps Lock could not be turned off ({status})");
        }
    }
    Ok(())
}

/// Modifiers held right now. Safe to call from any thread.
pub fn modifiers() -> Mods {
    tap::decode_mods(CGEventSource::flags_state(CGEventSourceStateID::CombinedSessionState))
}

const CORE_BRIGHTNESS: &CStr = c"/System/Library/PrivateFrameworks/CoreBrightness.framework/CoreBrightness";

fn backlight_client() -> Result<Retained<AnyObject>> {
    private::symbol(Some(CORE_BRIGHTNESS), c"OBJC_CLASS_$_KeyboardBrightnessClient")?;
    let class =
        AnyClass::get(c"KeyboardBrightnessClient").ok_or_else(|| anyhow!("The keyboard backlight is not available"))?;
    let client: Option<Retained<AnyObject>> = unsafe { msg_send![class, new] };
    client.ok_or_else(|| anyhow!("The keyboard backlight is not available"))
}

/// Changes the backlight of the built-in keyboard by a fraction of its range.
pub fn adjust_backlight(change: f32) -> Result<f32> {
    let client = backlight_client()?;
    let ids: Option<Retained<NSArray<NSNumber>>> = unsafe { msg_send![&client, copyKeyboardBacklightIDs] };
    let built_in = ids
        .iter()
        .flat_map(|ids| ids.iter())
        .map(|id| id.as_u64())
        .find(|id| unsafe { msg_send![&client, isKeyboardBuiltIn: *id] });
    let Some(id) = built_in else { bail!("This Mac has no built-in keyboard backlight") };
    let current: f32 = unsafe { msg_send![&client, brightnessForKeyboard: id] };
    let next = (current + change).clamp(0.0, 1.0);
    let done: bool = unsafe { msg_send![&client, setBrightness: next, forKeyboard: id] };
    if done { Ok(next) } else { bail!("The keyboard backlight did not change") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mappings_read_the_format_hidutil_writes() {
        let value = json!([{ SOURCE: CAPS_LOCK, TARGET: F18 }, { "other": 1 }]);
        assert_eq!(parse(&value), [Mapping { from: CAPS_LOCK, to: F18 }]);
        assert!(parse(&json!([])).is_empty());
    }
}
