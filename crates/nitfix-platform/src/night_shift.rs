//! Night Shift and True Tone through CoreBrightness.

use crate::private::symbol;
use anyhow::{Context, Result, bail};
use objc2::{
    encode::{Encode, Encoding},
    msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Bool},
};
use std::ffi::CStr;

const LIBRARY: &CStr = c"/System/Library/PrivateFrameworks/CoreBrightness.framework/CoreBrightness";

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Time {
    hour: i32,
    minute: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Schedule {
    from: Time,
    to: Time,
}

/// Memory layout of what `getBlueLightStatus:` fills in.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Status {
    active: Bool,
    enabled: Bool,
    sun_schedule_permitted: Bool,
    mode: i32,
    schedule: Schedule,
    disable_flags: u64,
    available: Bool,
}

unsafe impl Encode for Time {
    const ENCODING: Encoding = Encoding::Struct("?", &[i32::ENCODING, i32::ENCODING]);
}
unsafe impl Encode for Schedule {
    const ENCODING: Encoding = Encoding::Struct("?", &[Time::ENCODING, Time::ENCODING]);
}
unsafe impl Encode for Status {
    const ENCODING: Encoding = Encoding::Struct(
        "?",
        &[
            Bool::ENCODING,
            Bool::ENCODING,
            Bool::ENCODING,
            i32::ENCODING,
            Schedule::ENCODING,
            u64::ENCODING,
            Bool::ENCODING,
        ],
    );
}
unsafe impl objc2::RefEncode for Status {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Self::ENCODING);
}

fn class(name: &CStr) -> Result<&'static AnyClass> {
    // Loads the framework, which registers its classes.
    symbol(Some(LIBRARY), c"OBJC_CLASS_$_CBBlueLightClient")?;
    AnyClass::get(name).context("This macOS version has no brightness controls")
}

fn client(name: &CStr) -> Result<Retained<AnyObject>> {
    let class = class(name)?;
    let client: Option<Retained<AnyObject>> = unsafe { msg_send![class, new] };
    client.context("The display service did not respond")
}

fn night_shift_client() -> Result<Retained<AnyObject>> {
    let supported: bool = unsafe { msg_send![class(c"CBBlueLightClient")?, supportsBlueLightReduction] };
    if !supported {
        bail!("This Mac or its display does not support Night Shift");
    }
    client(c"CBBlueLightClient")
}

pub fn night_shift() -> Result<bool> {
    let mut status = Status::default();
    let read: bool = unsafe { msg_send![&*night_shift_client()?, getBlueLightStatus: &mut status] };
    if !read {
        bail!("The Night Shift state is not available");
    }
    Ok(status.enabled.as_bool())
}

/// Keeps the user's schedule.
pub fn set_night_shift(on: bool) -> Result<()> {
    let done: bool = unsafe { msg_send![&*night_shift_client()?, setEnabled: on] };
    if done { Ok(()) } else { bail!("Night Shift could not be changed") }
}

fn true_tone_client() -> Result<Retained<AnyObject>> {
    let client = client(c"CBTrueToneClient")?;
    let (supported, available): (bool, bool) =
        unsafe { (msg_send![&*client, supported], msg_send![&*client, available]) };
    if !supported || !available {
        bail!("This display does not support True Tone");
    }
    Ok(client)
}

pub fn true_tone() -> Result<bool> {
    let client = true_tone_client()?;
    Ok(unsafe { msg_send![&*client, enabled] })
}

pub fn set_true_tone(on: bool) -> Result<()> {
    let client = true_tone_client()?;
    let done: bool = unsafe { msg_send![&*client, setEnabled: on] };
    if done { Ok(()) } else { bail!("True Tone could not be changed") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_matches_the_system_layout() -> Result<()> {
        let method = class(c"CBBlueLightClient")?
            .instance_method(objc2::sel!(getBlueLightStatus:))
            .context("getBlueLightStatus: is gone")?;
        let encoding = method.argument_type(2).context("no argument")?.to_string_lossy().into_owned();
        assert_eq!(encoding, "^{?=BBBi{?={?=ii}{?=ii}}QB}");
        Ok(())
    }
}
