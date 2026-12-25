//! Sound devices, mute, volume, and which processes use sound right now.

use anyhow::{Context, Result, anyhow, bail};
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::AllocAnyThread;
use objc2_core_audio::{
    AudioHardwareCreateProcessTap, AudioHardwareDestroyProcessTap, AudioObjectAddPropertyListenerBlock,
    AudioObjectGetPropertyData, AudioObjectGetPropertyDataSize, AudioObjectHasProperty, AudioObjectIsPropertySettable,
    AudioObjectPropertyAddress, AudioObjectRemovePropertyListenerBlock, AudioObjectSetPropertyData, CATapDescription,
    CATapMuteBehavior,
};
use objc2_core_foundation::{CFRetained, CFString};
use objc2_foundation::{NSArray, NSNumber, NSString};
use std::{
    ffi::c_void,
    mem::MaybeUninit,
    ptr::{self, NonNull},
    sync::{Arc, Mutex, OnceLock, PoisonError},
};

const SYSTEM: u32 = 1;
const GLOBAL: u32 = code(b"glob");
const DEVICES: u32 = code(b"dev#");
const DEFAULT_INPUT: u32 = code(b"dIn ");
const DEFAULT_OUTPUT: u32 = code(b"dOut");
const PROCESSES: u32 = code(b"prs#");
const DEVICE_FOR_UID: u32 = code(b"uidd");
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
const PROCESS_PID: u32 = code(b"ppid");
const PROCESS_BUNDLE: u32 = code(b"pbid");
const PROCESS_INPUT: u32 = code(b"piri");
const PROCESS_OUTPUT: u32 = code(b"piro");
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
    unsafe { AudioObjectHasProperty(object, NonNull::from(&address)) }
}

fn settable(object: u32, address: AudioObjectPropertyAddress) -> bool {
    let mut settable = 0;
    has(object, address)
        && unsafe { AudioObjectIsPropertySettable(object, NonNull::from(&address), NonNull::from(&mut settable)) } == 0
        && settable != 0
}

/// `T` must be the C type of the property.
fn get<T: Copy>(object: u32, address: AudioObjectPropertyAddress) -> Option<T> {
    let mut value = MaybeUninit::<T>::uninit();
    let mut size = size_of::<T>() as u32;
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
    (status == 0 && size as usize == size_of::<T>()).then(|| unsafe { value.assume_init() })
}

fn get_ids(object: u32, address: AudioObjectPropertyAddress) -> Vec<u32> {
    let mut size = 0;
    let status = unsafe {
        AudioObjectGetPropertyDataSize(object, NonNull::from(&address), 0, ptr::null(), NonNull::from(&mut size))
    };
    if status != 0 || size == 0 {
        return Vec::new();
    }
    let mut ids = vec![0u32; size as usize / size_of::<u32>()];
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
    Some(unsafe { CFRetained::from_raw(text) }.to_string())
}

fn set<T: Copy>(object: u32, address: AudioObjectPropertyAddress, mut value: T) -> Result<()> {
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
    default_id(direction).and_then(Device::read)
}

fn default_id(direction: Direction) -> Option<u32> {
    get::<u32>(SYSTEM, address(direction.default_selector(), GLOBAL, 0)).filter(|id| *id != 0)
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

    /// The connected device with this uid.
    pub fn find(uid: &str) -> Option<Self> {
        let uid = CFString::from_str(uid);
        let uid: *const CFString = &*uid;
        let address = address(DEVICE_FOR_UID, GLOBAL, 0);
        let mut id = 0u32;
        let mut size = size_of::<u32>() as u32;
        let status = unsafe {
            AudioObjectGetPropertyData(
                SYSTEM,
                NonNull::from(&address),
                size_of::<*const CFString>() as u32,
                (&raw const uid).cast(),
                NonNull::from(&mut size),
                NonNull::from(&mut id).cast(),
            )
        };
        if status == 0 && id != 0 { Self::read(id) } else { None }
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioProcess {
    id: u32,
    pub pid: i32,
    pub bundle: String,
    pub playing: bool,
    pub recording: bool,
}

/// Processes that have used sound since they started.
pub fn processes() -> Vec<AudioProcess> {
    let flag = |id, selector| get::<u32>(id, address(selector, GLOBAL, 0)).unwrap_or(0) != 0;
    get_ids(SYSTEM, address(PROCESSES, GLOBAL, 0))
        .into_iter()
        .filter_map(|id| {
            Some(AudioProcess {
                id,
                pid: get(id, address(PROCESS_PID, GLOBAL, 0))?,
                bundle: get_text(id, address(PROCESS_BUNDLE, GLOBAL, 0)).unwrap_or_default(),
                playing: flag(id, PROCESS_OUTPUT),
                recording: flag(id, PROCESS_INPUT),
            })
        })
        .collect()
}

/// Whether any app records from a microphone right now.
pub fn microphone_in_use() -> bool {
    get_ids(SYSTEM, address(PROCESSES, GLOBAL, 0))
        .into_iter()
        .any(|id| get::<u32>(id, address(PROCESS_INPUT, GLOBAL, 0)).unwrap_or(0) != 0)
}

/// The app a helper process works for. An app is responsible for itself.
pub fn responsible_pid(pid: i32) -> Option<i32> {
    type Responsible = unsafe extern "C" fn(i32) -> i32;
    static LOOKUP: OnceLock<Option<Responsible>> = OnceLock::new();
    let lookup = (*LOOKUP.get_or_init(|| {
        let symbol = crate::private::symbol(None, c"responsibility_get_pid_responsible_for_pid").ok()?;
        Some(unsafe { std::mem::transmute::<NonNull<c_void>, Responsible>(symbol) })
    }))?;
    Some(unsafe { lookup(pid) }).filter(|pid| *pid > 0)
}

type Block = RcBlock<dyn Fn(u32, NonNull<AudioObjectPropertyAddress>)>;

struct Listener {
    object: u32,
    address: AudioObjectPropertyAddress,
    queue: DispatchRetained<DispatchQueue>,
    block: Block,
}

// Core Audio copies the block and calls it only on `queue`; the closures inside are Send + Sync.
unsafe impl Send for Listener {}

impl Listener {
    fn new(
        object: u32,
        address: AudioObjectPropertyAddress,
        queue: &DispatchRetained<DispatchQueue>,
        changed: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self> {
        let block: Block = RcBlock::new(move |_: u32, _: NonNull<AudioObjectPropertyAddress>| changed());
        let status = unsafe {
            AudioObjectAddPropertyListenerBlock(object, NonNull::from(&address), Some(queue), RcBlock::as_ptr(&block))
        };
        if status != 0 {
            bail!("Sound changes cannot be followed ({status})");
        }
        Ok(Self { object, address, queue: queue.clone(), block })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        unsafe {
            AudioObjectRemovePropertyListenerBlock(
                self.object,
                NonNull::from(&self.address),
                Some(&self.queue),
                RcBlock::as_ptr(&self.block),
            )
        };
    }
}

/// Follows sound changes until dropped.
pub struct Watch {
    // Dropped first, so the device listeners are not renewed afterwards.
    _system: Listener,
    _device: Arc<Mutex<Vec<Listener>>>,
}

fn queue() -> DispatchRetained<DispatchQueue> {
    DispatchQueue::new("io.github.itsthangtran.nitfix.audio", None)
}

/// Calls `changed` when the default device, its mute switch or its volume changes. Runs on a
/// private queue, so it must only hand the news on.
pub fn watch_default(direction: Direction, changed: impl Fn() + Send + Sync + 'static) -> Result<Watch> {
    let changed: Arc<dyn Fn() + Send + Sync> = Arc::new(changed);
    let queue = queue();
    let device = Arc::new(Mutex::new(Vec::new()));
    let follow = {
        let (changed, queue, device) =
            (changed.clone(), unsafe { crate::main_thread::AssertSend::new(queue.clone()) }, device.clone());
        let queue = Mutex::new(queue);
        move || {
            let Ok(queue) = queue.lock() else { return };
            let listeners = follow_device(direction, queue.get(), &changed);
            *device.lock().unwrap_or_else(PoisonError::into_inner) = listeners;
        }
    };
    follow();
    let system = Listener::new(SYSTEM, address(direction.default_selector(), GLOBAL, 0), &queue, move || {
        follow();
        changed();
    })?;
    Ok(Watch { _system: system, _device: device })
}

fn follow_device(
    direction: Direction,
    queue: &DispatchRetained<DispatchQueue>,
    changed: &Arc<dyn Fn() + Send + Sync>,
) -> Vec<Listener> {
    let Some(id) = default_id(direction) else { return Vec::new() };
    let scope = direction.scope();
    let mutes = ELEMENTS.map(|element| address(MUTE, scope, element));
    mutes
        .into_iter()
        .chain([address(MAIN_VOLUME, scope, 0)])
        .filter(|address| has(id, *address))
        .filter_map(|address| {
            let changed = changed.clone();
            Listener::new(id, address, queue, move || changed()).ok()
        })
        .collect()
}

/// Calls `changed` when a process with this bundle id starts or ends, or starts or stops playing.
pub fn watch_playing(bundle: &str, changed: impl Fn() + Send + Sync + 'static) -> Result<Watch> {
    let (bundle, changed): (_, Arc<dyn Fn() + Send + Sync>) = (bundle.to_owned(), Arc::new(changed));
    let queue = queue();
    let device = Arc::new(Mutex::new(Vec::new()));
    let follow = {
        let (changed, device) = (changed.clone(), device.clone());
        let queue = Mutex::new(unsafe { crate::main_thread::AssertSend::new(queue.clone()) });
        move || {
            let Ok(queue) = queue.lock() else { return };
            let listeners = processes().into_iter().filter(|process| process.bundle == bundle).filter_map(|process| {
                let changed = changed.clone();
                Listener::new(process.id, address(PROCESS_OUTPUT, GLOBAL, 0), queue.get(), move || changed()).ok()
            });
            *device.lock().unwrap_or_else(PoisonError::into_inner) = listeners.collect();
        }
    };
    follow();
    let system = Listener::new(SYSTEM, address(PROCESSES, GLOBAL, 0), &queue, move || {
        follow();
        changed();
    })?;
    Ok(Watch { _system: system, _device: device })
}

/// Silences some processes while it exists. Other sound is untouched. macOS may ask the user to
/// allow audio capture the first time.
pub struct SilentTap(u32);

impl SilentTap {
    pub fn new(processes: &[AudioProcess]) -> Result<Self> {
        let ids: Vec<_> = processes.iter().map(|process| NSNumber::new_u32(process.id)).collect();
        let mut tap = 0;
        let status = unsafe {
            let description = CATapDescription::initStereoMixdownOfProcesses(
                CATapDescription::alloc(),
                &NSArray::from_retained_slice(&ids),
            );
            description.setName(&NSString::from_str("Nitfix"));
            description.setPrivate(true);
            description.setMuteBehavior(CATapMuteBehavior::Muted);
            AudioHardwareCreateProcessTap(Some(&description), &mut tap)
        };
        (status == 0 && tap != 0)
            .then_some(Self(tap))
            .with_context(|| format!("Another app cannot be muted ({status})"))
    }
}

impl Drop for SilentTap {
    fn drop(&mut self) {
        unsafe { AudioHardwareDestroyProcessTap(self.0) };
    }
}
