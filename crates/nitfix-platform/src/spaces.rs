//! Spaces and focus of a single window through SkyLight. No public API covers either.

use crate::{cf, defaults, private, synth};
use anyhow::{Context, Result, anyhow, bail};
use objc2_core_foundation::{CFArray, CFData, CFNumber, CFRetained, CFString};
use objc2_core_graphics::{CGEvent, CGEventField, CGEventTapLocation};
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Display {
    pub id: String,
    pub current: u64,
    /// Desktops and fullscreen apps, left to right.
    pub spaces: Vec<u64>,
}

pub fn displays() -> Result<Vec<Display>> {
    let copy: unsafe extern "C" fn(i32) -> *mut CFArray =
        unsafe { function(Some(SKYLIGHT), c"SLSCopyManagedDisplaySpaces")? };
    let list = NonNull::new(unsafe { copy(connection()?) }).ok_or_else(|| anyhow!("Spaces are not available"))?;
    let list: CFRetained<CFArray> = unsafe { CFRetained::from_raw(list) };
    parse_displays(&cf::to_json(&list)?).context("The list of Spaces has an unknown format")
}

fn parse_displays(list: &Value) -> Option<Vec<Display>> {
    let id = |space: &Value| space.get("ManagedSpaceID")?.as_u64();
    list.as_array()?
        .iter()
        .map(|display| {
            Some(Display {
                id: display.get("Display Identifier")?.as_str()?.to_owned(),
                current: id(display.get("Current Space")?)?,
                spaces: display.get("Spaces")?.as_array()?.iter().map(id).collect::<Option<_>>()?,
            })
        })
        .collect()
}

/// The display with the active menu bar.
pub fn active_display() -> Result<Display> {
    let copy: unsafe extern "C" fn(i32) -> *mut CFString =
        unsafe { function(Some(SKYLIGHT), c"SLSCopyActiveMenuBarDisplayIdentifier")? };
    let active = NonNull::new(unsafe { copy(connection()?) }).map(|id| unsafe { CFRetained::from_raw(id) }.to_string());
    let mut displays = displays()?;
    let index = displays.iter().position(|display| Some(&display.id) == active.as_ref()).unwrap_or(0);
    if displays.is_empty() {
        bail!("Spaces are not available");
    }
    Ok(displays.swap_remove(index))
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Previous,
    Next,
}

/// Jumps one Space over on the display under the pointer by posting the trackpad swipe that
/// macOS itself listens to, flung so fast that no slide is drawn.
pub fn swipe(direction: Direction) -> Result<()> {
    let natural = defaults::Domain::global().read("com.apple.swipescrolldirection")?;
    let natural =
        natural.and_then(|value| value.as_bool().or_else(|| value.as_i64().map(|value| value != 0))).unwrap_or(true);
    let sign = if (direction == Direction::Next) == natural { -1.0 } else { 1.0 };
    let events = [Phase::Began, Phase::Changed, Phase::Ended].map(|phase| swipe_event(phase, sign));
    for event in events {
        // macOS ignores the swipe without a plain gesture event next to it.
        let companion = CGEvent::new(None).ok_or_else(|| anyhow!("The swipe could not be created"))?;
        CGEvent::set_integer_value_field(Some(&companion), EVENT_TYPE, 29);
        for event in [event?, companion] {
            CGEvent::set_integer_value_field(Some(&event), CGEventField::EventSourceUserData, synth::MAGIC);
            CGEvent::post(CGEventTapLocation::SessionEventTap, Some(&event));
        }
    }
    Ok(())
}

const EVENT_TYPE: CGEventField = CGEventField(55);

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Began = 1,
    Changed = 2,
    Ended = 4,
}

/// The smallest progress that still has a direction. More would show the slide.
const PROGRESS: f64 = 1.0 / 65536.0;
const FLING: f64 = 9999.0;
const HORIZONTAL: i64 = 1;

fn swipe_event(phase: Phase, sign: f64) -> Result<CFRetained<CGEvent>> {
    let event = CGEvent::new(None).ok_or_else(|| anyhow!("The swipe could not be created"))?;
    let velocity = if phase == Phase::Ended { sign * FLING } else { 0.0 };
    for (field, value) in [(55, 30), (110, 23), (132, phase as i64), (134, phase as i64), (123, HORIZONTAL)] {
        CGEvent::set_integer_value_field(Some(&event), CGEventField(field), value);
    }
    for (field, value) in [(124, sign * PROGRESS), (125, 0.1), (129, velocity), (138, 3.0)] {
        CGEvent::set_double_value_field(Some(&event), CGEventField(field), value);
    }
    let data = CGEvent::new_data(None, Some(&event)).ok_or_else(|| anyhow!("The swipe could not be encoded"))?;
    let mut bytes = data.to_vec();
    if !bytes.starts_with(&[0, 0, 0, 2]) {
        bail!("The event format of this macOS version is unknown");
    }
    append_hid_record(&mut bytes, CGEvent::timestamp(Some(&event)), phase, sign * PROGRESS, velocity);
    CGEvent::from_data(None, Some(&CFData::from_bytes(&bytes))).ok_or_else(|| anyhow!("The swipe could not be decoded"))
}

/// macOS 27 reads swipes from the HID record inside the event and ignores the public fields.
fn append_hid_record(bytes: &mut Vec<u8>, timestamp: u64, phase: Phase, progress: f64, velocity: f64) {
    const RECORD_FIELD: u16 = 4205;
    const DOCK_SWIPE: u32 = 23;
    const VELOCITY: u32 = 9;
    const PRIMARY_FLAVOR: u16 = 3;
    let fixed = |value: f64| ((value * 65536.0) as i32).to_le_bytes();
    let ended = phase == Phase::Ended;
    let mut record = Vec::with_capacity(96);
    record.extend(timestamp.to_le_bytes());
    record.extend([0; 16]); // sender, options, attribute length
    record.extend((1 + u32::from(ended)).to_le_bytes());
    let mut header = |size: u32, kind: u32, options: u32, depth: u8, body: &[u8]| {
        [size, kind, options].iter().for_each(|word| record.extend(word.to_le_bytes()));
        record.extend([depth, 0, 0, 0]);
        record.extend(body);
    };
    let mut swipe = Vec::with_capacity(24);
    swipe.extend(fixed(0.1));
    swipe.extend([0; 12]); // y, z, mask
    swipe.extend((HORIZONTAL as u16).to_le_bytes());
    swipe.extend(PRIMARY_FLAVOR.to_le_bytes());
    swipe.extend(fixed(progress));
    header(40, DOCK_SWIPE, (phase as u32) << 24, 0, &swipe);
    if ended {
        let mut speed = [0; 12];
        speed[..4].copy_from_slice(&fixed(velocity));
        header(28, VELOCITY, 0, 1, &speed);
    }
    bytes.extend((record.len() as u16).to_be_bytes());
    bytes.extend(RECORD_FIELD.to_be_bytes());
    bytes.extend(record);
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

/// Makes one window the key window without raising the other windows of its app. Raise it with
/// `AXRaise` first.
pub fn focus_window(pid: i32, window: u32) -> Result<()> {
    const USER_GENERATED: u32 = 0x200;
    let set_front: unsafe extern "C" fn(*const Serial, u32, u32) -> i32 =
        unsafe { function(Some(SKYLIGHT), c"_SLPSSetFrontProcessWithOptions")? };
    let post: unsafe extern "C" fn(*const Serial, *const u8) -> i32 =
        unsafe { function(Some(SKYLIGHT), c"SLPSPostEventRecordTo")? };
    let serial = serial_of(pid)?;
    if unsafe { set_front(&serial, window, USER_GENERATED) } != 0 {
        bail!("The window could not be focused");
    }
    // A press and release that hit no view, which is what moves key focus inside the app.
    for state in [1, 2] {
        unsafe { post(&serial, key_window_record(window, state).as_ptr()) };
    }
    Ok(())
}

fn key_window_record(window: u32, state: u8) -> [u8; 0xF8] {
    let mut record = [0; 0xF8];
    record[0x04] = 0xF8;
    record[0x08] = 0x0D;
    record[0x3C..0x40].copy_from_slice(&window.to_le_bytes());
    record[0x8A] = state;
    record
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn displays_keep_the_order_of_spaces() {
        let list = json!([{
            "Display Identifier": "A",
            "Current Space": {"ManagedSpaceID": 17, "type": 0},
            "Spaces": [{"ManagedSpaceID": 1}, {"ManagedSpaceID": 17, "TileLayoutManager": {}}],
        }]);
        assert_eq!(parse_displays(&list), Some(vec![Display { id: "A".into(), current: 17, spaces: vec![1, 17] }]));
        assert_eq!(parse_displays(&json!([{"Spaces": []}])), None);
    }

    #[test]
    fn swipe_events_survive_encoding() -> Result<()> {
        for (phase, extra) in [(Phase::Began, 72), (Phase::Ended, 100)] {
            let event = swipe_event(phase, -1.0)?;
            assert_eq!(CGEvent::integer_value_field(Some(&event), CGEventField(132)), phase as i64);
            let mut bytes = Vec::new();
            append_hid_record(&mut bytes, 0, phase, PROGRESS, FLING);
            assert_eq!(bytes.len(), extra);
            assert_eq!(u16::from_be_bytes([bytes[0], bytes[1]]) as usize, bytes.len() - 4);
        }
        Ok(())
    }
}
