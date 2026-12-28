//! System-wide hotkeys. They work without any permission and swallow the key press.

use crate::{main_thread, main_thread::AssertSend};
use anyhow::{Result, anyhow, bail};
use nitfix_core::settings::Hotkey;
use std::{
    cell::Cell,
    collections::HashMap,
    ffi::c_void,
    ptr,
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicU32, Ordering},
    },
};

const SIGNATURE: u32 = u32::from_be_bytes(*b"NtFx");
const NOT_HANDLED: i32 = -9874;
const ALREADY_USED: i32 = -9878;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct HotKeyId {
    signature: u32,
    id: u32,
}

#[repr(C)]
struct EventType {
    class: u32,
    kind: u32,
}

type Handler = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetEventDispatcherTarget() -> *mut c_void;
    fn InstallEventHandler(
        target: *mut c_void,
        handler: Handler,
        count: usize,
        types: *const EventType,
        data: *mut c_void,
        out: *mut *mut c_void,
    ) -> i32;
    fn GetEventParameter(
        event: *mut c_void,
        name: u32,
        kind: u32,
        actual_kind: *mut u32,
        size: usize,
        actual_size: *mut usize,
        out: *mut c_void,
    ) -> i32;
    fn RegisterEventHotKey(
        key: u32,
        mods: u32,
        id: HotKeyId,
        target: *mut c_void,
        options: u32,
        out: *mut *mut c_void,
    ) -> i32;
    fn UnregisterEventHotKey(hotkey: *mut c_void) -> i32;
}

type Action = Arc<dyn Fn() + Send + Sync>;

static ACTIONS: LazyLock<Mutex<HashMap<u32, Action>>> = LazyLock::new(Mutex::default);
static NEXT: AtomicU32 = AtomicU32::new(1);

/// Active until dropped.
pub struct Registration {
    id: u32,
    raw: *mut c_void,
}

// SAFETY: The pointer is never read here, only passed back to Carbon, and that on the main thread.
unsafe impl Send for Registration {}

/// `on_press` runs on the main thread, so it should only post work elsewhere.
pub fn register(hotkey: Hotkey, on_press: impl Fn() + Send + Sync + 'static) -> Result<Registration> {
    let mods = carbon_mods(hotkey)?;
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    actions(|actions| actions.insert(id, Arc::new(on_press)))?;
    // Made on the main thread, so one that comes after the wait has an owner too and gives the shortcut back.
    let registration = main_thread::call(move || {
        install_handler()?;
        let mut raw = ptr::null_mut();
        let hotkey_id = HotKeyId { signature: SIGNATURE, id };
        // SAFETY: Carbon is not thread safe, and `main_thread::call` runs this on the main thread. The
        // types above are those of CarbonEvents.h, and `raw` can take the one pointer it stores.
        let status = unsafe {
            RegisterEventHotKey(u32::from(hotkey.key.0), mods, hotkey_id, GetEventDispatcherTarget(), 0, &mut raw)
        };
        match status {
            0 => Ok(Registration { id, raw }),
            ALREADY_USED => bail!("This shortcut is already in use"),
            status => bail!("macOS does not allow this shortcut ({status})"),
        }
    });
    let registration = registration.and_then(|registration| registration);
    if registration.is_err() {
        actions(|actions| actions.remove(&id))?;
    }
    registration
}

impl Drop for Registration {
    fn drop(&mut self) {
        let _ = actions(|actions| actions.remove(&self.id));
        // SAFETY: The pointer goes to the main thread, the one that Carbon gave it out on.
        let raw = unsafe { AssertSend::new(self.raw) };
        main_thread::run(move || {
            // SAFETY: On the main thread, as Carbon needs. The pointer is from a registration that
            // succeeded, and its only owner is being dropped, so this happens once.
            unsafe { UnregisterEventHotKey(raw.into_inner()) };
        });
    }
}

fn actions<R>(work: impl FnOnce(&mut HashMap<u32, Action>) -> R) -> Result<R> {
    ACTIONS
        .lock()
        .map(|mut actions| work(&mut actions))
        .map_err(|_| anyhow!("Shortcuts stopped after an internal error"))
}

fn carbon_mods(hotkey: Hotkey) -> Result<u32> {
    let mods = hotkey.mods;
    let is_f_key =
        matches!(hotkey.key.0, 64 | 79 | 80 | 90 | 96..=101 | 103 | 105..=107 | 109 | 111 | 113 | 118 | 120 | 122);
    if mods.function && !is_f_key {
        bail!("Shortcuts cannot use the fn key");
    }
    let bits = [(mods.command, 0x100), (mods.shift, 0x200), (mods.option, 0x800), (mods.control, 0x1000)];
    let bits = bits.iter().filter(|(on, _)| *on).fold(0, |bits, (_, bit)| bits | bit);
    if bits & !0x200 == 0 && !is_f_key {
        bail!("Add Command, Option or Control to the shortcut");
    }
    Ok(bits)
}

fn install_handler() -> Result<()> {
    thread_local!(static INSTALLED: Cell<bool> = const { Cell::new(false) });
    if INSTALLED.get() {
        return Ok(());
    }
    let pressed = EventType { class: u32::from_be_bytes(*b"keyb"), kind: 5 };
    // SAFETY: Only `register` calls this, on the main thread, as Carbon needs. The list has the one
    // entry that the count says and is read during the call. `on_event` has the type of a handler, is
    // never removed and needs no data. The out pointer may be null.
    let status = unsafe {
        InstallEventHandler(GetEventDispatcherTarget(), on_event, 1, &pressed, ptr::null_mut(), ptr::null_mut())
    };
    if status != 0 {
        bail!("Shortcuts are not available ({status})");
    }
    INSTALLED.set(true);
    Ok(())
}

unsafe extern "C" fn on_event(_next: *mut c_void, event: *mut c_void, _data: *mut c_void) -> i32 {
    let mut id = HotKeyId::default();
    // SAFETY: Carbon owns the event until this handler returns. It writes at most the size given, and
    // `HotKeyId` has the layout of `EventHotKeyID`, the type asked for. Both other outputs may be null.
    let status = unsafe {
        GetEventParameter(
            event,
            u32::from_be_bytes(*b"----"),
            u32::from_be_bytes(*b"hkid"),
            ptr::null_mut(),
            size_of::<HotKeyId>(),
            ptr::null_mut(),
            (&raw mut id).cast(),
        )
    };
    if status != 0 || id.signature != SIGNATURE {
        return NOT_HANDLED;
    }
    if let Ok(Some(action)) = actions(|actions| actions.get(&id.id).cloned()) {
        action();
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use nitfix_core::{Key, Mods};

    #[test]
    fn shortcuts_that_would_swallow_typing_are_refused() {
        let shift = Mods { shift: true, ..Mods::default() };
        assert!(carbon_mods(Hotkey { key: Key(0), mods: Mods::default() }).is_err());
        assert!(carbon_mods(Hotkey { key: Key(0), mods: shift }).is_err());
        assert_eq!(carbon_mods(Hotkey { key: Key(122), mods: Mods::default() }).ok(), Some(0));
        let mods = Mods { command: true, control: true, ..shift };
        assert_eq!(carbon_mods(Hotkey { key: Key(0), mods }).ok(), Some(0x1300));
    }
}
