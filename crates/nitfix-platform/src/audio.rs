//! Sound devices, mute and volume.

use anyhow::{Result, anyhow, bail};
use objc2_core_audio::{
    AudioObjectGetPropertyData, AudioObjectGetPropertyDataSize, AudioObjectHasProperty, AudioObjectIsPropertySettable,
    AudioObjectPropertyAddress, AudioObjectSetPropertyData,
};
use objc2_core_foundation::{CFRetained, CFString};
use std::{
    ffi::c_void,
    mem::MaybeUninit,
    ptr::{self, NonNull},
};

const SYSTEM: u32 = 1;
const GLOBAL: u32 = code(b"glob");
const DEVICES: u32 = code(b"dev#");
const DEFAULT_INPUT: u32 = code(b"dIn ");
const DEFAULT_OUTPUT: u32 = code(b"dOut");
const NAME: u32 = code(b"lnam");
const UID: u32 = code(b"uid ");
const STREAMS: u32 = code(b"stm#");
const HIDDEN: u32 = code(b"hidn");
const CAN_BE_DEFAULT: u32 = code(b"dflt");
const TRANSPORT: u32 = code(b"tran");
const MUTE: u32 = code(b"mute");
const VOLUME: u32 = code(b"volm");
/// The one volume the system slider shows, whatever the channels are.
const MAIN_VOLUME: u32 = code(b"vmvc");
/// The whole device, then its left and right channels.
const ELEMENTS: [u32; 3] = [0, 1, 2];

const fn code(text: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*text)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Input,
    Output,
}

impl Direction {
    fn scope(self) -> u32 {
        match self {
            Self::Input => code(b"inpt"),
            Self::Output => code(b"outp"),
        }
    }

    fn default_selector(self) -> u32 {
        match self {
            Self::Input => DEFAULT_INPUT,
            Self::Output => DEFAULT_OUTPUT,
        }
    }
}

fn address(selector: u32, scope: u32, element: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress { mSelector: selector, mScope: scope, mElement: element }
}

fn has(object: u32, address: AudioObjectPropertyAddress) -> bool {
    // SAFETY: The address is a local that is only read during the call. An unknown object has nothing.
    unsafe { AudioObjectHasProperty(object, NonNull::from(&address)) }
}

fn settable(object: u32, address: AudioObjectPropertyAddress) -> bool {
    let mut settable = 0;
    // SAFETY: The address is only read during the call, and `settable` is the `Boolean` it fills.
    has(object, address)
        && unsafe { AudioObjectIsPropertySettable(object, NonNull::from(&address), NonNull::from(&mut settable)) } == 0
        && settable != 0
}

/// `T` must be the C type of the property.
fn get<T: Copy>(object: u32, address: AudioObjectPropertyAddress) -> Option<T> {
    let mut value = MaybeUninit::<T>::uninit();
    let mut size = size_of::<T>() as u32;
    // SAFETY: Writes at most `size` bytes, the size of `value`, and the written number back to `size`.
    // These properties take no qualifier, so it may be null.
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&address),
            0,
            ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast(),
        )
    };
    // SAFETY: All of `value` was written, checked first. Every caller, all in this file, asks for the C
    // type that the Core Audio headers give the property: `u32`, `f32` or a string pointer.
    (status == 0 && size as usize == size_of::<T>()).then(|| unsafe { value.assume_init() })
}

fn get_ids(object: u32, address: AudioObjectPropertyAddress) -> Vec<u32> {
    let mut size = 0;
    // SAFETY: The address is only read during the call, and `size` is the `u32` it fills. These
    // properties take no qualifier, so it may be null.
    let status = unsafe {
        AudioObjectGetPropertyDataSize(object, NonNull::from(&address), 0, ptr::null(), NonNull::from(&mut size))
    };
    if status != 0 || size == 0 {
        return Vec::new();
    }
    let mut ids = vec![0u32; size as usize / size_of::<u32>()];
    // SAFETY: Writes at most `size` bytes, even if the list has grown. That is the length of `ids`,
    // because both properties read this way are lists of 4 byte ids.
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&address),
            0,
            ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(ids.as_mut_slice()).cast(),
        )
    };
    if status != 0 {
        return Vec::new();
    }
    // The list can shrink between the two calls.
    ids.truncate(size as usize / size_of::<u32>());
    ids
}

fn get_text(object: u32, address: AudioObjectPropertyAddress) -> Option<String> {
    let text = NonNull::new(get::<*mut CFString>(object, address)?)?;
    // SAFETY: Not null. AudioHardwareBase.h makes the caller release the name and the uid, the two
    // properties read this way, so the one reference is ours.
    Some(unsafe { CFRetained::from_raw(text) }.to_string())
}

fn set<T: Copy>(object: u32, address: AudioObjectPropertyAddress, mut value: T) -> Result<()> {
    // SAFETY: Reads `size_of::<T>()` bytes from `value` during the call. Every caller, all in this file,
    // passes the C type of the property. These properties take no qualifier, so it may be null.
    let status = unsafe {
        AudioObjectSetPropertyData(
            object,
            NonNull::from(&address),
            0,
            ptr::null(),
            size_of::<T>() as u32,
            NonNull::from(&mut value).cast::<c_void>(),
        )
    };
    if status == 0 { Ok(()) } else { Err(anyhow!("The sound device refused the change ({status})")) }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    id: u32,
    pub name: String,
    /// Stays the same when the device is unplugged and comes back.
    pub uid: String,
}

/// Devices the user can choose in Sound settings.
pub fn devices(direction: Direction) -> Vec<Device> {
    let scope = direction.scope();
    get_ids(SYSTEM, address(DEVICES, GLOBAL, 0))
        .into_iter()
        .filter(|id| !get_ids(*id, address(STREAMS, scope, 0)).is_empty())
        .filter(|id| get::<u32>(*id, address(HIDDEN, GLOBAL, 0)).unwrap_or(0) == 0)
        .filter(|id| get::<u32>(*id, address(CAN_BE_DEFAULT, scope, 0)).unwrap_or(1) != 0)
        .filter_map(Device::read)
        .collect()
}

pub fn default_device(direction: Direction) -> Option<Device> {
    get::<u32>(SYSTEM, address(direction.default_selector(), GLOBAL, 0)).filter(|id| *id != 0).and_then(Device::read)
}

pub fn set_default(direction: Direction, device: &Device) -> Result<()> {
    set(SYSTEM, address(direction.default_selector(), GLOBAL, 0), device.id)
}

impl Device {
    fn read(id: u32) -> Option<Self> {
        let uid = get_text(id, address(UID, GLOBAL, 0))?;
        let name = get_text(id, address(NAME, GLOBAL, 0)).unwrap_or_else(|| uid.clone());
        Some(Self { id, name, uid })
    }

    pub fn is_bluetooth(&self) -> bool {
        let transport = get::<u32>(self.id, address(TRANSPORT, GLOBAL, 0));
        transport == Some(code(b"blue")) || transport == Some(code(b"blea"))
    }

    fn volumes(&self, direction: Direction) -> impl Iterator<Item = AudioObjectPropertyAddress> {
        let (id, scope) = (self.id, direction.scope());
        let main = address(MAIN_VOLUME, scope, 0);
        let whole = settable(id, main);
        let channels = ELEMENTS.map(|element| address(VOLUME, scope, element)).into_iter();
        whole.then_some(main).into_iter().chain(channels.filter(move |channel| !whole && settable(id, *channel)))
    }

    /// 0 to 1. `None` when the device has no volume of its own.
    pub fn volume(&self, direction: Direction) -> Option<f32> {
        self.volumes(direction).filter_map(|address| get::<f32>(self.id, address)).reduce(f32::max)
    }

    pub fn set_volume(&self, direction: Direction, volume: f32) -> Result<()> {
        let mut done = false;
        for address in self.volumes(direction) {
            set(self.id, address, volume.clamp(0.0, 1.0))?;
            done = true;
        }
        if done { Ok(()) } else { bail!("{} has no volume control", self.name) }
    }

    fn mutes(&self, direction: Direction) -> impl Iterator<Item = AudioObjectPropertyAddress> {
        let (id, scope) = (self.id, direction.scope());
        ELEMENTS.map(|element| address(MUTE, scope, element)).into_iter().filter(move |address| settable(id, *address))
    }

    /// `None` when the device has no mute switch.
    pub fn muted(&self, direction: Direction) -> Option<bool> {
        self.mutes(direction)
            .filter_map(|address| get::<u32>(self.id, address))
            .map(|value| value != 0)
            .reduce(|a, b| a && b)
    }

    pub fn set_muted(&self, direction: Direction, muted: bool) -> Result<()> {
        let mut done = false;
        for address in self.mutes(direction) {
            set(self.id, address, u32::from(muted))?;
            done = true;
        }
        if done { Ok(()) } else { bail!("{} cannot be muted", self.name) }
    }
}
