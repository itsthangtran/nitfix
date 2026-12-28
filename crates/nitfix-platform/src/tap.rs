//! The event tap of all fixes. The engine starts it; features add `InputFilter`s through `Host`.

use crate::{input_lock, log, main_thread::AssertSend, synth};
use anyhow::{Result, anyhow};
use block2::RcBlock;
use nitfix_core::{Input, Key, KeyEvent, Mods, MouseButton, Verdict};
use objc2::rc::autoreleasepool;
use objc2_app_kit::NSEvent;
use objc2_application_services::AXIsProcessTrusted;
use objc2_core_foundation::{CFMachPort, CFRetained, CFRunLoop, CFRunLoopRunResult, kCFRunLoopDefaultMode};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventTapProxy,
    CGEventType,
};
use std::{
    ffi::c_void,
    ptr::NonNull,
    sync::{Mutex, PoisonError, mpsc},
    thread::JoinHandle,
};

const SYSTEM_DEFINED: CGEventType = CGEventType(14);
const MEDIA_SUBTYPE: i16 = 8;
const FN_KEY: Key = Key(63);
/// Seconds between checks that Accessibility is still granted. A tap that outlives its
/// permission can swallow all input, so it must go away on its own.
const TRUST_CHECK: f64 = 3.0;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn IsSecureEventInputEnabled() -> u8;
}

/// Call once on the main thread before any other thread starts. See `secure_input`.
pub fn prepare() {
    secure_input();
}

/// True while an app such as a password field hides typing from everyone else.
pub(crate) fn secure_input() -> bool {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    // SAFETY: Declared above as in CarbonEventsCore.h: no arguments, one byte back, and no memory
    // handed out. The header calls it "not thread safe", so the lock keeps our threads apart. Apple
    // promises nothing more. Seen in macOS 27.3 (26C62): the first call maps memory of the window
    // server and keeps the address, which `prepare` does before other threads run, and later calls
    // only read there. If mapping fails, it answers false and the next call tries again. Look again
    // with each major macOS.
    unsafe { IsSecureEventInputEnabled() != 0 }
}

/// Runs until dropped.
pub struct Tap {
    run_loop: AssertSend<CFRetained<CFRunLoop>>,
    thread: Option<JoinHandle<()>>,
}

struct Context<F> {
    port: Option<CFRetained<CFMachPort>>,
    on_input: F,
    /// Keys the callback saw go down but not up.
    held: Vec<Key>,
    mods: Mods,
    lost: bool,
}

/// Starts the tap on its own thread. `on_input` runs there for every event and must not block
/// or panic. `on_lost` runs there once if the system takes
/// the permission or the tap itself away.
pub fn start<F>(on_input: F, on_lost: impl FnOnce() + Send + 'static) -> Result<Tap>
where
    F: FnMut(&Input) -> Verdict + Send + 'static,
{
    let (tx, rx) = mpsc::channel();
    let thread = std::thread::Builder::new().name("nitfix-tap".into()).spawn(move || {
        if serve(on_input, &tx) {
            on_lost();
        }
    })?;
    let run_loop = rx.recv().map_err(|_| anyhow!("The event tap thread stopped"))??;
    Ok(Tap { run_loop, thread: Some(thread) })
}

impl Drop for Tap {
    fn drop(&mut self) {
        let run_loop = self.run_loop.get();
        // A queued block, unlike a bare stop, also works before the loop starts running.
        let stop = RcBlock::new(|| {
            if let Some(current) = CFRunLoop::current() {
                current.stop();
            }
        });
        // SAFETY: The mode is a string, as asked for. The loop keeps its own copy of the block, which
        // captures nothing, so it may run on the tap thread. Run loops accept blocks from any
        // thread, and our reference keeps this one alive even if its thread has ended.
        unsafe { run_loop.perform_block(kCFRunLoopDefaultMode.map(|mode| mode.as_ref()), Some(&stop)) };
        run_loop.wake_up();
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            log::error("event tap thread panicked");
        }
    }
}

fn mask() -> u64 {
    [
        CGEventType::KeyDown,
        CGEventType::KeyUp,
        CGEventType::FlagsChanged,
        SYSTEM_DEFINED,
        CGEventType::LeftMouseDown,
        CGEventType::LeftMouseUp,
        CGEventType::RightMouseDown,
        CGEventType::RightMouseUp,
        CGEventType::OtherMouseDown,
        CGEventType::OtherMouseUp,
        CGEventType::MouseMoved,
        CGEventType::LeftMouseDragged,
        CGEventType::RightMouseDragged,
        CGEventType::OtherMouseDragged,
    ]
    .iter()
    .fold(0, |mask, kind| mask | 1 << kind.0)
}

/// Runs the current thread's loop until asked to stop, and then returns false, or until the
/// system took the port or the permission away.
fn pump(port: &CFMachPort, interval: f64, is_lost: impl Fn() -> bool, is_trusted: impl Fn() -> bool) -> bool {
    loop {
        // SAFETY: A constant that CoreFoundation sets before our code runs and never changes.
        match CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, interval, false) {
            CFRunLoopRunResult::TimedOut if port.is_valid() && is_trusted() => {}
            CFRunLoopRunResult::Stopped => return is_lost(),
            // An invalid port takes its source with it, and a loop without sources finishes.
            _ => return true,
        }
    }
}

/// Returns true when the tap was lost.
fn serve<F: FnMut(&Input) -> Verdict>(
    on_input: F,
    ready: &mpsc::Sender<Result<AssertSend<CFRetained<CFRunLoop>>>>,
) -> bool {
    let context =
        Box::into_raw(Box::new(Context { port: None, on_input, held: Vec::new(), mods: Mods::default(), lost: false }));
    // SAFETY: `on_event::<F>` casts the pointer back to the `Context<F>` it is here. The callback
    // runs only from the source added to this thread's loop below, and the context is freed after
    // that source is gone.
    let port = unsafe {
        CGEvent::tap_create(
            CGEventTapLocation::SessionEventTap,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::Default,
            mask(),
            Some(on_event::<F>),
            context.cast(),
        )
    };
    let source = port.as_ref().and_then(|port| CFMachPort::new_run_loop_source(None, Some(port), 0));
    let (Some(port), Some(source), Some(run_loop)) = (port, source, CFRunLoop::current()) else {
        // SAFETY: From `Box::into_raw` above. No source was added to a loop, so no callback has it.
        drop(unsafe { Box::from_raw(context) });
        let _ = ready.send(Err(anyhow!("Input access needs the Accessibility permission")));
        return false;
    };
    // SAFETY: A constant that CoreFoundation sets before our code runs and never changes.
    let mode = unsafe { kCFRunLoopDefaultMode };
    // SAFETY: The source is not in the loop yet, so the callback cannot hold a reference.
    unsafe { (*context).port = Some(port.clone()) };
    run_loop.add_source(Some(&source), mode);
    CGEvent::tap_enable(&port, true);
    // SAFETY: Its new owner only queues a block, wakes the loop and releases it. CoreFoundation
    // allows all three from any thread.
    let _ = ready.send(Ok(unsafe { AssertSend::new(run_loop.clone()) }));
    // SAFETY: `pump` calls both closures between runs of the loop on this thread. The callback runs
    // only inside the loop, so its reference to the context is gone. The trust check takes nothing.
    let lost = pump(&port, TRUST_CHECK, || unsafe { (*context).lost }, || unsafe { AXIsProcessTrusted() });
    if port.is_valid() {
        CGEvent::tap_enable(&port, false);
    } else {
        log::error("the system closed the input tap");
    }
    run_loop.remove_source(Some(&source), mode);
    port.invalidate();
    // SAFETY: From `Box::into_raw` above. The source is removed and the port closed, and callbacks
    // ran only on this thread, so none is running or can start.
    drop(unsafe { Box::from_raw(context) });
    lost
}

unsafe extern "C-unwind" fn on_event<F: FnMut(&Input) -> Verdict>(
    proxy: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    context: *mut c_void,
) -> *mut CGEvent {
    // SAFETY: `serve::<F>` passed a `Context<F>` that it frees only after the last callback. All
    // callbacks run on its thread, one at a time: nothing below turns the run loop, and `on_input`
    // may not block. `serve` itself touches the context only while the loop is not running.
    let context = unsafe { &mut *context.cast::<Context<F>>() };
    if kind == CGEventType::TapDisabledByTimeout || kind == CGEventType::TapDisabledByUserInput {
        context.release_held();
        // SAFETY: Takes nothing and only asks the system about this process.
        if unsafe { AXIsProcessTrusted() } {
            if let Some(port) = &context.port {
                CGEvent::tap_enable(port, true);
            }
        } else {
            context.lost = true;
            if let Some(run_loop) = CFRunLoop::current() {
                run_loop.stop();
            }
        }
        return event.as_ptr();
    }
    let keep = event.as_ptr();
    // Whichever tap comes first, no fix may act on input that is locked away.
    if input_lock::is_locked() {
        context.release_held();
        return keep;
    }
    // SAFETY: The system owns the event and keeps it alive until this callback returns.
    let event = unsafe { event.as_ref() };
    if CGEvent::integer_value_field(Some(event), CGEventField::EventSourceUserData) == synth::MAGIC {
        return keep;
    }
    let is_key = matches!(kind, CGEventType::KeyDown | CGEventType::KeyUp | CGEventType::FlagsChanged);
    let may_be_stuck = !context.held.is_empty() || context.mods != Mods::default();
    if (is_key || (may_be_stuck && kind != CGEventType::MouseMoved)) && secure_input() {
        context.release_held();
        if is_key {
            return keep;
        }
    }
    let Some(input) = decode(kind, event, context.mods.function) else { return keep };
    context.track(&input);
    match (context.on_input)(&input) {
        Verdict::Pass => keep,
        Verdict::Consume => std::ptr::null_mut(),
        Verdict::Replace(events) => {
            for event in events.iter().flat_map(synth::build) {
                // SAFETY: The system gave this callback the proxy, and it is valid until we return.
                unsafe { CGEvent::tap_post_event(proxy, Some(&event)) };
            }
            std::ptr::null_mut()
        }
    }
}

impl<F: FnMut(&Input) -> Verdict> Context<F> {
    fn track(&mut self, input: &Input) {
        match input {
            Input::KeyDown(event) if !self.held.contains(&event.key) => self.held.push(event.key),
            Input::KeyUp(event) => self.held.retain(|key| *key != event.key),
            Input::ModsChanged { mods, .. } => self.mods = *mods,
            _ => {}
        }
    }

    /// Key releases are lost while the tap is paused. Reports them so no filter is left
    /// believing a key is still down.
    fn release_held(&mut self) {
        for key in std::mem::take(&mut self.held) {
            (self.on_input)(&Input::KeyUp(KeyEvent { key, mods: Mods::default(), repeat: false }));
        }
        let mods = std::mem::take(&mut self.mods);
        if mods != Mods::default() {
            for (held, key) in
                [(mods.command, 55), (mods.shift, 56), (mods.option, 58), (mods.control, 59), (mods.function, FN_KEY.0)]
            {
                if held {
                    (self.on_input)(&Input::ModsChanged { key: Key(key), mods: Mods::default() });
                }
            }
        }
    }
}

pub(crate) fn decode_mods(flags: CGEventFlags) -> Mods {
    Mods {
        command: flags.contains(CGEventFlags::MaskCommand),
        shift: flags.contains(CGEventFlags::MaskShift),
        option: flags.contains(CGEventFlags::MaskAlternate),
        control: flags.contains(CGEventFlags::MaskControl),
        function: flags.contains(CGEventFlags::MaskSecondaryFn),
    }
}

/// Arrow, navigation and F keys always carry the fn flag, whether or not fn is held.
pub(crate) fn implies_function(key: Key) -> bool {
    matches!(key.0, 64 | 79 | 80 | 90 | 96..=101 | 103 | 105..=107 | 109 | 111 | 113..=126)
}

fn key_mods(key: Key, flags: CGEventFlags, fn_held: bool) -> Mods {
    let mods = decode_mods(flags);
    if implies_function(key) { Mods { function: fn_held, ..mods } } else { mods }
}

/// Splits `data1` of a subtype 8 system event into key code, down and repeat.
fn decode_media(data: i64) -> (u8, bool, bool) {
    ((data >> 16) as u8, (data >> 8) & 0xFF == 0x0A, data & 1 == 1)
}

fn button(number: i64) -> MouseButton {
    match number {
        0 => MouseButton::Left,
        1 => MouseButton::Right,
        2 => MouseButton::Middle,
        other => MouseButton::Other(u8::try_from(other).unwrap_or(u8::MAX)),
    }
}

fn decode(kind: CGEventType, event: &CGEvent, fn_held: bool) -> Option<Input> {
    let int = |field| CGEvent::integer_value_field(Some(event), field);
    let flags = CGEvent::flags(Some(event));
    let at = || {
        let point = CGEvent::location(Some(event));
        (point.x, point.y)
    };
    let key = || {
        let key = Key(int(CGEventField::KeyboardEventKeycode) as u16);
        KeyEvent { key, mods: key_mods(key, flags, fn_held), repeat: int(CGEventField::KeyboardEventAutorepeat) != 0 }
    };
    let pressed = || button(int(CGEventField::MouseEventButtonNumber));
    Some(match kind {
        CGEventType::KeyDown => Input::KeyDown(key()),
        CGEventType::KeyUp => Input::KeyUp(key()),
        CGEventType::FlagsChanged => {
            Input::ModsChanged { key: Key(int(CGEventField::KeyboardEventKeycode) as u16), mods: decode_mods(flags) }
        }
        CGEventType::MouseMoved => Input::MouseMoved { at: at() },
        CGEventType::LeftMouseDown | CGEventType::RightMouseDown | CGEventType::OtherMouseDown => Input::MouseDown {
            button: pressed(),
            at: at(),
            mods: decode_mods(flags),
            clicks: int(CGEventField::MouseEventClickState).clamp(0, 255) as u8,
        },
        CGEventType::LeftMouseUp | CGEventType::RightMouseUp | CGEventType::OtherMouseUp => {
            Input::MouseUp { button: pressed(), at: at(), mods: decode_mods(flags) }
        }
        CGEventType::LeftMouseDragged | CGEventType::RightMouseDragged | CGEventType::OtherMouseDragged => {
            Input::MouseDragged { button: pressed(), at: at() }
        }
        SYSTEM_DEFINED => autoreleasepool(|_| {
            let event = NSEvent::eventWithCGEvent(event)?;
            if event.subtype().0 != MEDIA_SUBTYPE {
                return None;
            }
            let (code, down, repeat) = decode_media(event.data1() as i64);
            Some(Input::MediaKey { code, down, repeat, mods: decode_mods(flags) })
        })?,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nitfix_core::Synth;
    use objc2_app_kit::{NSEventModifierFlags, NSEventType};
    use objc2_core_foundation::CGPoint;

    const LEFT_ARROW: Key = Key(123);

    /// A plain port with a source on this thread's loop, as the tap has.
    fn port_on_this_loop() -> CFRetained<CFMachPort> {
        // SAFETY: Without a callback there is no context to keep alive, and both pointers may be null.
        let port = unsafe { CFMachPort::new(None, None, std::ptr::null_mut(), std::ptr::null_mut()) }.expect("port");
        let source = CFMachPort::new_run_loop_source(None, Some(&port), 0).expect("source");
        // SAFETY: A constant that CoreFoundation sets before our code runs and never changes.
        CFRunLoop::current().expect("loop").add_source(Some(&source), unsafe { kCFRunLoopDefaultMode });
        port
    }

    #[test]
    fn a_port_closed_by_the_system_counts_as_lost() {
        let port = port_on_this_loop();
        let checks = std::cell::Cell::new(0);
        let close_on_second_check = || {
            checks.set(checks.get() + 1);
            if checks.get() == 2 {
                port.invalidate();
            }
            true
        };
        assert!(pump(&port, 0.01, || false, close_on_second_check));
        assert_eq!(checks.get(), 2);
    }

    #[test]
    fn a_requested_stop_is_not_a_loss_but_a_missing_permission_is() {
        let port = port_on_this_loop();
        let stop = RcBlock::new(|| CFRunLoop::current().expect("loop").stop());
        let current = CFRunLoop::current().expect("loop");
        for lost in [false, true] {
            // SAFETY: The mode is a string, as asked for, and the block runs on this same thread.
            unsafe { current.perform_block(kCFRunLoopDefaultMode.map(|mode| mode.as_ref()), Some(&stop)) };
            assert_eq!(pump(&port, 5.0, || lost, || true), lost);
        }
        assert!(pump(&port, 0.01, || false, || false));
        port.invalidate();
    }

    #[test]
    fn media_key_data_splits_into_code_state_and_repeat() {
        assert_eq!(decode_media(0x0010_0A00), (16, true, false));
        assert_eq!(decode_media(0x0010_0A01), (16, true, true));
        assert_eq!(decode_media(0x0007_0B00), (7, false, false));
    }

    fn media_event(code: u8, down: bool) -> Option<CFRetained<CGEvent>> {
        let state: isize = if down { 0x0A } else { 0x0B };
        let event =
            NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
                NSEventType::SystemDefined,
                CGPoint { x: 0.0, y: 0.0 },
                NSEventModifierFlags(0),
                0.0,
                0,
                None,
                MEDIA_SUBTYPE,
                (isize::from(code) << 16) | (state << 8),
                -1,
            )?;
        Some(event.CGEvent()?.into())
    }

    #[test]
    fn media_events_decode_from_a_real_event() {
        for (down, code) in [(true, 16), (false, 7)] {
            let event = media_event(code, down).expect("media event");
            let kind = CGEvent::r#type(Some(&event));
            assert_eq!(kind, SYSTEM_DEFINED);
            assert_eq!(
                decode(kind, &event, false),
                Some(Input::MediaKey { code, down, repeat: false, mods: Mods::default() })
            );
        }
    }

    #[test]
    fn modifiers_decode_independently() {
        let flags = CGEventFlags::MaskCommand | CGEventFlags::MaskShift;
        assert_eq!(decode_mods(flags), Mods { command: true, shift: true, ..Mods::default() });
        let flags = CGEventFlags::MaskAlternate
            | CGEventFlags::MaskControl
            | CGEventFlags::MaskSecondaryFn
            | CGEventFlags::MaskAlphaShift;
        assert_eq!(decode_mods(flags), Mods { option: true, control: true, function: true, ..Mods::default() });
    }

    #[test]
    fn arrow_keys_report_fn_only_when_it_is_held() {
        let flags = CGEventFlags::MaskSecondaryFn | CGEventFlags::MaskCommand;
        assert!(!key_mods(LEFT_ARROW, flags, false).function);
        assert!(key_mods(LEFT_ARROW, flags, true).function);
        assert!(key_mods(Key(0), flags, false).function);
    }

    #[test]
    fn synthesized_keys_and_clicks_decode_back_and_carry_the_mark() {
        let mods = Mods { command: true, ..Mods::default() };
        let events = synth::build(&Synth::KeyTap { key: LEFT_ARROW, mods });
        let decoded: Vec<_> =
            events.iter().filter_map(|event| decode(CGEvent::r#type(Some(event)), event, false)).collect();
        let key = KeyEvent { key: LEFT_ARROW, mods, repeat: false };
        assert_eq!(decoded, [Input::KeyDown(key), Input::KeyUp(key)]);
        let events = synth::build(&Synth::Click { button: MouseButton::Other(4), at: (10.0, 20.0), mods });
        assert!(
            events
                .iter()
                .all(|event| CGEvent::integer_value_field(Some(event), CGEventField::EventSourceUserData)
                    == synth::MAGIC)
        );
        assert_eq!(
            decode(CGEvent::r#type(Some(&events[0])), &events[0], false),
            Some(Input::MouseDown { button: MouseButton::Other(4), at: (10.0, 20.0), mods, clicks: 1 })
        );
    }

    #[test]
    fn pausing_releases_every_held_key() {
        let mut seen = Vec::new();
        let mut context = Context {
            port: None,
            on_input: |input: &Input| {
                seen.push(input.clone());
                Verdict::Consume
            },
            held: Vec::new(),
            mods: Mods::default(),
            lost: false,
        };
        context.track(&Input::KeyDown(KeyEvent { key: Key(4), mods: Mods::default(), repeat: false }));
        context.track(&Input::ModsChanged { key: Key(55), mods: Mods { command: true, ..Mods::default() } });
        context.release_held();
        context.release_held();
        assert_eq!(
            seen,
            [
                Input::KeyUp(KeyEvent { key: Key(4), mods: Mods::default(), repeat: false }),
                Input::ModsChanged { key: Key(55), mods: Mods::default() },
            ]
        );
    }
}
