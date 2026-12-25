//! Whether F1 to F12 act as standard function keys, changed the way System Settings does it.

use crate::defaults::Domain;
use anyhow::{Result, bail};
use objc2::{rc::Retained, runtime::AnyObject};
use objc2_core_foundation::CFString;
use objc2_foundation::{NSDictionary, NSDistributedNotificationCenter, NSNumber, NSString};
use serde_json::json;
use std::{
    ffi::{c_char, c_void},
    ptr,
};

const STATE_KEY: &str = "com.apple.keyboard.fnState";
const PARAM_CONNECT: u32 = 1;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOServiceMatching(name: *const c_char) -> *mut c_void;
    fn IOServiceGetMatchingService(port: u32, matching: *mut c_void) -> u32;
    fn IOServiceOpen(service: u32, task: u32, kind: u32, connection: *mut u32) -> i32;
    fn IOServiceClose(connection: u32) -> i32;
    fn IOObjectRelease(object: u32) -> i32;
    fn IOHIDSetParameter(connection: u32, key: &CFString, bytes: *const c_void, size: u32) -> i32;
    static mach_task_self_: u32;
}

pub fn standard() -> Result<bool> {
    let value = Domain::global().read(STATE_KEY)?;
    Ok(value.is_some_and(|value| value.as_bool().unwrap_or_else(|| value.as_i64().is_some_and(|number| number != 0))))
}

pub fn set_standard(on: bool) -> Result<()> {
    set_driver(on)?;
    Domain::global().write(STATE_KEY, Some(&json!(on)))?;
    let state: Retained<AnyObject> = NSNumber::new_bool(on).into();
    let info = NSDictionary::from_retained_objects(&[&*NSString::from_str("state")], &[state]);
    // NSDistributedNotificationCenter only accepts property list values, which these are.
    unsafe {
        NSDistributedNotificationCenter::defaultCenter().postNotificationName_object_userInfo_deliverImmediately(
            &NSString::from_str("com.apple.keyboard.fnstatedidchange"),
            None,
            Some(info.cast_unchecked()),
            true,
        );
    }
    Ok(())
}

fn set_driver(on: bool) -> Result<()> {
    let mode = u64::from(on);
    let status = unsafe {
        let service = IOServiceGetMatchingService(0, IOServiceMatching(c"IOHIDSystem".as_ptr()));
        if service == 0 {
            bail!("The keyboard driver was not found");
        }
        let mut connection = 0;
        let mut status = IOServiceOpen(service, mach_task_self_, PARAM_CONNECT, &mut connection);
        IOObjectRelease(service);
        if status == 0 {
            status = IOHIDSetParameter(connection, &CFString::from_str("HIDFKeyMode"), ptr::from_ref(&mode).cast(), 8);
            IOServiceClose(connection);
        }
        status
    };
    if status == 0 { Ok(()) } else { bail!("The function keys could not be changed ({status:#x})") }
}
