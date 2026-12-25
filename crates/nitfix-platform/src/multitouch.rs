//! Raw trackpad touches from the private MultitouchSupport framework.

use crate::private;
use anyhow::{Result, anyhow};
use objc2_core_foundation::{CFArray, CFRetained, CFType, CGPoint};
use objc2_core_graphics::{CGEvent, CGEventField, CGEventTapLocation, CGEventType, CGMouseButton};
use std::{
    ffi::{CStr, c_void},
    ptr::NonNull,
    sync::{
        Mutex, OnceLock, RwLock,
        atomic::{AtomicU64, Ordering},
    },
};

const LIBRARY: &CStr = c"/System/Library/PrivateFrameworks/MultitouchSupport.framework/MultitouchSupport";
const MAKE_TOUCH: i32 = 3;
const TOUCHING: i32 = 4;

#[repr(C)]
#[derive(Clone, Copy)]
struct Vector {
    x: f32,
    y: f32,
    dx: f32,
    dy: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Touch {
    frame: i32,
    time: f64,
    id: i32,
    state: i32,
    finger: i32,
    hand: i32,
    normalized: Vector,
    total: f32,
    pressure: f32,
    angle: f32,
    major: f32,
    minor: f32,
    absolute: Vector,
    unknown: [i32; 2],
    density: f32,
}

/// A finger on the glass. The origin is the bottom left corner and both axes run to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finger {
    pub id: i32,
    pub x: f32,
    pub y: f32,
}

/// Every finger touching one trackpad at `time`, in seconds.
pub struct Frame<'a> {
    pub device: usize,
    pub time: f64,
    pub fingers: &'a [Finger],
}

type Device = *mut c_void;
type Callback = unsafe extern "C" fn(Device, *const Touch, i32, f64, i32) -> i32;

struct Api {
    list: unsafe extern "C" fn() -> *mut CFArray,
    register: unsafe extern "C" fn(Device, Callback),
    unregister: unsafe extern "C" fn(Device, Callback),
    start: unsafe extern "C" fn(Device, i32) -> i32,
    stop: unsafe extern "C" fn(Device) -> i32,
}

fn api() -> Result<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    let load = || -> Result<Api> {
        let find = |name| private::symbol(Some(LIBRARY), name);
        unsafe {
            Ok(Api {
                list: std::mem::transmute::<NonNull<c_void>, unsafe extern "C" fn() -> *mut CFArray>(find(
                    c"MTDeviceCreateList",
                )?),
                register: std::mem::transmute::<NonNull<c_void>, unsafe extern "C" fn(Device, Callback)>(find(
                    c"MTRegisterContactFrameCallback",
                )?),
                unregister: std::mem::transmute::<NonNull<c_void>, unsafe extern "C" fn(Device, Callback)>(find(
                    c"MTUnregisterContactFrameCallback",
                )?),
                start: std::mem::transmute::<NonNull<c_void>, unsafe extern "C" fn(Device, i32) -> i32>(find(
                    c"MTDeviceStart",
                )?),
                stop: std::mem::transmute::<NonNull<c_void>, unsafe extern "C" fn(Device) -> i32>(find(
                    c"MTDeviceStop",
                )?),
            })
        }
    };
    API.get_or_init(|| load().ok())
        .as_ref()
        .ok_or_else(|| anyhow!("Trackpad gestures are not available on this macOS version"))
}

type Sink = Box<dyn Fn(&Frame) + Send + Sync>;

static SINKS: RwLock<Vec<(u64, Sink)>> = RwLock::new(Vec::new());
static DEVICES: Mutex<Option<Devices>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(1);

/// Trackpads that are sending frames.
struct Devices {
    list: CFRetained<CFArray>,
}

// Only touched while `DEVICES` is locked.
unsafe impl Send for Devices {}

impl Devices {
    fn start(api: &Api) -> Option<Self> {
        let list = NonNull::new(unsafe { (api.list)() })?;
        let devices = Self { list: unsafe { CFRetained::from_raw(list) } };
        for device in devices.each() {
            unsafe {
                (api.register)(device, on_frame);
                (api.start)(device, 0);
            }
        }
        Some(devices)
    }

    fn each(&self) -> Vec<Device> {
        let list = unsafe { &*(&raw const *self.list).cast::<CFArray<CFType>>() };
        list.iter().map(|device| CFRetained::as_ptr(&device).as_ptr().cast()).collect()
    }

    fn stop(self, api: &Api) {
        for device in self.each() {
            unsafe {
                (api.unregister)(device, on_frame);
                (api.stop)(device);
            }
        }
    }
}

/// Frames arrive until dropped.
pub struct Watch(u64);

/// `sink` runs on a private thread for every frame, about 100 times a second while touched, and
/// must neither block nor drop a [`Watch`]. A Mac without a trackpad simply sends nothing.
pub fn watch(sink: impl Fn(&Frame) + Send + Sync + 'static) -> Result<Watch> {
    let api = api()?;
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let broken = || anyhow!("Trackpad gestures stopped after an internal error");
    SINKS.write().map_err(|_| broken())?.push((id, Box::new(sink)));
    let watch = Watch(id);
    let mut devices = DEVICES.lock().map_err(|_| broken())?;
    if devices.is_none() {
        *devices = Devices::start(api);
    }
    Ok(watch)
}

impl Drop for Watch {
    fn drop(&mut self) {
        let empty = SINKS.write().is_ok_and(|mut sinks| {
            sinks.retain(|(id, _)| *id != self.0);
            sinks.is_empty()
        });
        if empty
            && let (Ok(api), Ok(mut devices)) = (api(), DEVICES.lock())
            && let Some(devices) = devices.take()
        {
            devices.stop(api);
        }
    }
}

/// Finds trackpads that were connected or removed. `force` also restarts the known ones, which
/// is needed after sleep.
pub fn refresh(force: bool) {
    let (Ok(api), Ok(mut devices)) = (api(), DEVICES.lock()) else { return };
    let Some(current) = devices.as_ref() else { return };
    let Some(found) = NonNull::new(unsafe { (api.list)() }) else { return };
    let count = unsafe { CFRetained::from_raw(found) }.count();
    if (force || count != current.list.count())
        && let Some(old) = devices.take()
    {
        old.stop(api);
        *devices = Devices::start(api);
    }
}

unsafe extern "C" fn on_frame(device: Device, touches: *const Touch, count: i32, time: f64, _frame: i32) -> i32 {
    const MOST: usize = 16;
    let mut fingers = [Finger { id: 0, x: 0.0, y: 0.0 }; MOST];
    let mut used = 0;
    if !touches.is_null() {
        let touches = unsafe { std::slice::from_raw_parts(touches, usize::try_from(count).unwrap_or(0)) };
        for touch in touches.iter().filter(|touch| matches!(touch.state, MAKE_TOUCH | TOUCHING)).take(MOST) {
            fingers[used] = Finger { id: touch.id, x: touch.normalized.x, y: touch.normalized.y };
            used += 1;
        }
    }
    if let Ok(sinks) = SINKS.read() {
        let frame = Frame { device: device as usize, time, fingers: &fingers[..used] };
        sinks.iter().for_each(|(_, sink)| sink(&frame));
    }
    0
}

/// Middle-clicks like a real mouse: unlike `synth` clicks, other features see this one.
pub fn middle_click((x, y): (f64, f64)) {
    for kind in [CGEventType::OtherMouseDown, CGEventType::OtherMouseUp] {
        if let Some(event) = CGEvent::new_mouse_event(None, kind, CGPoint { x, y }, CGMouseButton::Center) {
            CGEvent::set_integer_value_field(Some(&event), CGEventField::MouseEventClickState, 1);
            CGEvent::post(CGEventTapLocation::SessionEventTap, Some(&event));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touches_match_the_layout_of_the_private_framework() {
        assert_eq!(size_of::<Touch>(), 96);
        assert_eq!(std::mem::offset_of!(Touch, state), 20);
        assert_eq!(std::mem::offset_of!(Touch, normalized), 32);
    }
}
