//! Keeps every key, click, scroll and gesture from all apps until Command is pressed six times.
//!
//! A person who cannot leave this has to force the Mac off, so one thread owns all of it: its own
//! event tap, the time limit, the cover and the pointer. It ends without help from the engine.

use crate::{apps, log, overlay, power, private, synth, tap};
use anyhow::{Result, anyhow, bail};
use objc2_application_services::AXIsProcessTrusted;
use objc2_core_foundation::{
    CFBoolean, CFDictionary, CFMachPort, CFNumber, CFRetained, CFRunLoop, CFRunLoopRunResult, CFString, CFType, CGRect,
    kCFRunLoopDefaultMode,
};
use objc2_core_graphics::{
    CGAssociateMouseAndMouseCursorPosition, CGDisplayBounds, CGDisplayHideCursor, CGDisplayShowCursor, CGError,
    CGEvent, CGEventField, CGEventFlags, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventTapProxy,
    CGEventType, CGGetActiveDisplayList, CGMainDisplayID, CGSessionCopyCurrentDictionary,
};
use std::{
    ffi::c_void,
    ptr::NonNull,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

const PRESSES: u32 = 6;
const PRESS_GAP: Duration = Duration::from_secs(2);
/// Seconds between checks for the time limit and for everything else that ends the lock.
const TICK: f64 = 1.0;
const EVERY_EVENT: u64 = u64::MAX;
/// How long the screens may stay black after the lock before Nitfix ends itself to clear them.
const CLOSE_TIME: Duration = Duration::from_secs(5);
const LEFT_COMMAND: i64 = 55;
const RIGHT_COMMAND: i64 = 54;

static LOCKED: AtomicBool = AtomicBool::new(false);

/// True while no app, and no other part of Nitfix, may react to input.
pub(crate) fn is_locked() -> bool {
    LOCKED.load(Ordering::Acquire)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Held {
    Key(i64),
    Button(i64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    Down {
        what: Held,
        repeat: bool,
    },
    Up(Held),
    /// A change of a modifier key. Its flag stays on while the same key on the other side is down.
    Modifier {
        key: i64,
        flag: bool,
    },
    Other,
}

/// Decides about each event. Allocates only for what is held at the same time.
struct Gate {
    locked: bool,
    presses: u32,
    last_press: Option<Instant>,
    /// What went down during the lock. Other releases pass, so nothing pressed before it is left
    /// stuck.
    held: Vec<Held>,
}

impl Gate {
    fn new() -> Self {
        Self { locked: true, presses: 0, last_press: None, held: Vec::with_capacity(16) }
    }

    /// True when no app may see the event. After the lock this still holds for the repeats of a key
    /// that something lies on. A new press of it means that its release got lost.
    fn swallows(&mut self, event: Event, now: Instant) -> bool {
        match event {
            Event::Modifier { key, flag } => {
                let what = Held::Key(key);
                let is_down = flag && !self.held.contains(&what);
                self.swallows(if is_down { Event::Down { what, repeat: false } } else { Event::Up(what) }, now)
            }
            Event::Down { what, repeat } => {
                let known = self.held.contains(&what);
                if self.locked && !known && !repeat {
                    self.held.push(what);
                    self.count(what, now);
                }
                if !self.locked && !repeat {
                    self.held.retain(|other| *other != what);
                }
                self.locked || (known && repeat)
            }
            Event::Up(what) => {
                let index = self.held.iter().position(|other| *other == what);
                index.map(|index| self.held.swap_remove(index));
                // On the release, so that no app sees Command held down. The press may be forgotten
                // when macOS paused the tap in between.
                let is_way_out = self.locked && is_command(what) && self.presses >= PRESSES;
                if is_way_out {
                    self.locked = false;
                }
                is_way_out || index.is_some()
            }
            Event::Other => self.locked,
        }
    }

    fn count(&mut self, what: Held, now: Instant) {
        if !is_command(what) {
            self.presses = 0;
            return;
        }
        let in_time = self.last_press.is_some_and(|last| now.duration_since(last) < PRESS_GAP);
        self.presses = if in_time { self.presses + 1 } else { 1 };
        self.last_press = Some(now);
    }
}

fn is_command(what: Held) -> bool {
    matches!(what, Held::Key(LEFT_COMMAND | RIGHT_COMMAND))
}

fn read(kind: CGEventType, event: &CGEvent) -> Event {
    let int = |field| CGEvent::integer_value_field(Some(event), field);
    let key = || int(CGEventField::KeyboardEventKeycode);
    let button = || Held::Button(int(CGEventField::MouseEventButtonNumber));
    match kind {
        CGEventType::KeyDown => {
            Event::Down { what: Held::Key(key()), repeat: int(CGEventField::KeyboardEventAutorepeat) != 0 }
        }
        CGEventType::KeyUp => Event::Up(Held::Key(key())),
        CGEventType::FlagsChanged => {
            let key = key();
            let flag = match key {
                LEFT_COMMAND | RIGHT_COMMAND => CGEventFlags::MaskCommand,
                56 | 60 => CGEventFlags::MaskShift,
                58 | 61 => CGEventFlags::MaskAlternate,
                59 | 62 => CGEventFlags::MaskControl,
                63 => CGEventFlags::MaskSecondaryFn,
                // Caps Lock has no release of its own.
                _ => return Event::Other,
            };
            Event::Modifier { key, flag: CGEvent::flags(Some(event)).contains(flag) }
        }
        CGEventType::LeftMouseDown | CGEventType::RightMouseDown | CGEventType::OtherMouseDown => {
            Event::Down { what: button(), repeat: false }
        }
        CGEventType::LeftMouseUp | CGEventType::RightMouseUp | CGEventType::OtherMouseUp => Event::Up(button()),
        _ => Event::Other,
    }
}

struct Context {
    port: Option<CFRetained<CFMachPort>>,
    gate: Gate,
}

unsafe extern "C-unwind" fn on_event(
    _: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    context: *mut c_void,
) -> *mut CGEvent {
    // SAFETY: `serve` passed a `Context` that it frees only after the last callback. All callbacks
    // run on its thread, one at a time: nothing below turns the run loop. `serve` and `hold` touch
    // the context only while the loop is not running.
    let context = unsafe { &mut *context.cast::<Context>() };
    let keep = event.as_ptr();
    if matches!(kind, CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput) {
        context.gate.held.clear();
        if let Some(port) = &context.port {
            CGEvent::tap_enable(port, true);
        }
        return keep;
    }
    // SAFETY: The system owns the event and keeps it alive until this callback returns.
    let event = unsafe { event.as_ref() };
    // Sent by Nitfix for a press from before the lock, so it says nothing about the person's keys.
    if CGEvent::integer_value_field(Some(event), CGEventField::EventSourceUserData) == synth::MAGIC {
        return if context.gate.locked { std::ptr::null_mut() } else { keep };
    }
    let was_locked = context.gate.locked;
    let swallowed = context.gate.swallows(read(kind, event), Instant::now());
    if (was_locked && !context.gate.locked) || (!context.gate.locked && context.gate.held.is_empty()) {
        // The thread leaves its loop and takes the cover down.
        if let Some(run_loop) = CFRunLoop::current() {
            run_loop.stop();
        }
    }
    if swallowed { std::ptr::null_mut() } else { keep }
}

/// Everything the lock shows and changes. Undone in the order that gives a person the Mac back.
struct Session {
    black: bool,
    _awake: Option<power::Awake>,
}

impl Session {
    fn begin(black: bool, text: &str) -> Result<Self> {
        overlay::show_cover(text.to_owned(), black)?;
        let awake = if black { power::keep_awake().inspect_err(|error| log::error(error)).ok() } else { None };
        CGAssociateMouseAndMouseCursorPosition(false);
        if black && let Err(error) = hide_pointer() {
            log::error(format_args!("{error:#}"));
        }
        LOCKED.store(true, Ordering::Release);
        Ok(Self { black, _awake: awake })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        LOCKED.store(false, Ordering::Release);
        CGAssociateMouseAndMouseCursorPosition(true);
        let closed = overlay::close_cover();
        if !self.black {
            return;
        }
        CGDisplayShowCursor(CGMainDisplayID());
        if closed.recv_timeout(CLOSE_TIME).is_err() {
            // A stuck main thread leaves the screens black. macOS closes the windows of a process
            // that ended.
            log::error("the cover could not be closed, so Nitfix ends");
            // SAFETY: Allowed on any thread. Unlike `exit` it runs no handlers, which could race with
            // the other threads or wait for the stuck one.
            unsafe { libc::_exit(1) };
        }
    }
}

/// Without this property macOS ignores a background app that hides the pointer.
fn hide_pointer() -> Result<()> {
    type Connection = unsafe extern "C" fn() -> i32;
    type SetProperty = unsafe extern "C" fn(i32, i32, *const CFString, *const c_void) -> i32;
    // SAFETY: A function pointer is as large as the address and never null. No header declares this
    // function, so its type, an `int` from nothing, is an assumption that only the running app proves.
    let connection =
        unsafe { std::mem::transmute::<NonNull<c_void>, Connection>(private::symbol(None, c"CGSMainConnectionID")?) };
    // SAFETY: As above. The assumed type is two connections, a string key and any CF value.
    let set = unsafe {
        std::mem::transmute::<NonNull<c_void>, SetProperty>(private::symbol(None, c"CGSSetConnectionProperty")?)
    };
    let key = CFString::from_static_str("SetsCursorInBackground");
    // SAFETY: The library with both functions is never unloaded. The key is a string and the value a
    // `CFBoolean`, and both live through the call, which keeps its own reference if it needs one.
    let status = unsafe {
        let id = connection();
        set(id, id, &*key, (&raw const *CFBoolean::new(true)).cast())
    };
    if status != 0 || CGDisplayHideCursor(CGMainDisplayID()) != CGError::Success {
        bail!("The pointer could not be hidden");
    }
    Ok(())
}

fn login_session<R>(key: &str, read: impl FnOnce(&CFType) -> Option<R>) -> Option<R> {
    let session = CGSessionCopyCurrentDictionary()?;
    // SAFETY: CGSession.h names string keys, and every value is a CF object. Its type is checked by
    // `read`.
    let session: CFRetained<CFDictionary<CFString, CFType>> = unsafe { CFRetained::cast_unchecked(session) };
    read(&*session.get(&CFString::from_str(key))?)
}

fn screen_locked() -> bool {
    login_session("CGSSessionScreenIsLocked", |value| Some(value.downcast_ref::<CFBoolean>()?.as_bool()))
        .unwrap_or(false)
}

/// The app that turned Secure Keyboard Entry on.
fn secure_app() -> String {
    login_session("kCGSSessionSecureInputPID", |value| value.downcast_ref::<CFNumber>()?.as_i32())
        .and_then(apps::get)
        .map(|app| app.name)
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "An app".into())
}

/// Changes when a display is connected, removed or rearranged. Does not need the main thread.
fn displays() -> Vec<CGRect> {
    let (mut ids, mut count) = ([0; 16], 0);
    // SAFETY: Writes at most as many ids as the length says fit in `ids`, and their number to `count`.
    unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) };
    ids.iter().take(count as usize).map(|id| CGDisplayBounds(*id)).collect()
}

/// Locked until the person leaves, the limit is over, or this is dropped.
pub struct InputLock {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl InputLock {
    /// `black` covers every display. Otherwise the screen stays visible with `text` on top.
    pub fn start(black: bool, text: String, limit: Duration) -> Result<Self> {
        if is_locked() {
            bail!("Input is already locked");
        }
        if tap::secure_input() {
            bail!(
                "{} is reading a password, which hides the way out from Nitfix. Finish or close that first.",
                secure_app()
            );
        }
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let stopped = stop.clone();
        let thread = std::thread::Builder::new()
            .name("nitfix-lock".into())
            .spawn(move || serve(black, &text, limit, &stopped, &tx))?;
        rx.recv().map_err(|_| anyhow!("The lock stopped"))??;
        Ok(Self { stop, thread: Some(thread) })
    }
}

impl Drop for InputLock {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            log::error("the lock thread panicked");
        }
    }
}

fn serve(black: bool, text: &str, limit: Duration, stop: &AtomicBool, ready: &mpsc::Sender<Result<()>>) {
    let context = Box::into_raw(Box::new(Context { port: None, gate: Gate::new() }));
    // SAFETY: `on_event` casts the pointer back to the `Context` it is here. The callback runs only
    // from the source added to this thread's loop below, and the context is freed after that source
    // is gone.
    let port = unsafe {
        CGEvent::tap_create(
            CGEventTapLocation::SessionEventTap,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::Default,
            EVERY_EVENT,
            Some(on_event),
            context.cast(),
        )
    };
    let source = port.as_ref().and_then(|port| CFMachPort::new_run_loop_source(None, Some(port), 0));
    let (Some(port), Some(source), Some(run_loop)) = (port, source, CFRunLoop::current()) else {
        // SAFETY: From `Box::into_raw` above. No source was added to a loop, so no callback has it.
        drop(unsafe { Box::from_raw(context) });
        let _ = ready.send(Err(anyhow!("Input access needs the Accessibility permission")));
        return;
    };
    // Nothing may be swallowed before the way out is on the screen.
    CGEvent::tap_enable(&port, false);
    match Session::begin(black, text) {
        Ok(session) => {
            // SAFETY: The source is not in the loop yet, so the callback cannot hold a reference.
            unsafe { (*context).port = Some(port.clone()) };
            // SAFETY: A constant that CoreFoundation sets before our code runs and never changes.
            let mode = unsafe { kCFRunLoopDefaultMode };
            run_loop.add_source(Some(&source), mode);
            CGEvent::tap_enable(&port, true);
            let _ = ready.send(Ok(()));
            hold(&port, context, session, (black, text), Instant::now() + limit, stop);
            run_loop.remove_source(Some(&source), mode);
        }
        Err(error) => {
            let _ = ready.send(Err(error));
        }
    }
    port.invalidate();
    // SAFETY: From `Box::into_raw` above. `hold` has returned, the source is not in the loop and the
    // port is closed. Callbacks ran only on this thread, so none is running or can start.
    drop(unsafe { Box::from_raw(context) });
}

/// Runs until nothing has to be swallowed any more.
fn hold(
    port: &CFMachPort,
    context: *mut Context,
    session: Session,
    (black, text): (bool, &str),
    deadline: Instant,
    stop: &AtomicBool,
) {
    let mut session = Some(session);
    let mut layout = displays();
    loop {
        // SAFETY: A constant that CoreFoundation sets before our code runs and never changes.
        let result = CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, TICK, false);
        // SAFETY: `serve` frees the context after this function. The callback runs only inside the
        // loop above, on this thread, so its reference is gone, and `gate` is not used again once
        // the loop runs next.
        let gate = unsafe { &mut (*context).gate };
        // SAFETY: The trust check takes nothing and only asks the system about this process.
        let lost = !matches!(result, CFRunLoopRunResult::TimedOut | CFRunLoopRunResult::Stopped)
            || !port.is_valid()
            || !unsafe { AXIsProcessTrusted() };
        if lost || stop.load(Ordering::Acquire) {
            CGEvent::tap_enable(port, false);
            return;
        }
        if Instant::now() >= deadline || tap::secure_input() || screen_locked() {
            gate.locked = false;
        }
        if !gate.locked {
            let is_done = gate.held.is_empty();
            if is_done {
                // Before the cover, whose end may take a moment.
                CGEvent::tap_enable(port, false);
            }
            session = None;
            if is_done {
                return;
            }
        } else if session.is_some() {
            let now = displays();
            if now != layout {
                overlay::move_cover(text.to_owned(), black);
                layout = now;
            }
        }
        if !CGEvent::tap_is_enabled(port) {
            gate.held.clear();
            CGEvent::tap_enable(port, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::{collection::vec, option::weighted, prelude::*, sample::select};

    struct Bench {
        gate: Gate,
        now: Instant,
    }

    impl Bench {
        fn new() -> Self {
            Self { gate: Gate::new(), now: Instant::now() }
        }

        fn send(&mut self, event: Event) -> bool {
            self.gate.swallows(event, self.now)
        }

        /// Presses and releases a Command key after a pause.
        fn command(&mut self, millis: u64, key: i64) -> [bool; 2] {
            self.now += Duration::from_millis(millis);
            [true, false].map(|flag| self.send(Event::Modifier { key, flag }))
        }

        fn commands(&mut self, times: u32) {
            for _ in 0..times {
                assert_eq!(self.command(100, LEFT_COMMAND), [true, true]);
            }
        }
    }

    /// What macOS sends, after a pause in milliseconds. `None` is a tap that it paused.
    type Step = (Option<Event>, u64);

    fn held() -> impl Strategy<Value = Held> {
        prop_oneof![
            select(vec![LEFT_COMMAND, RIGHT_COMMAND, 56, 60, 12, 13]).prop_map(Held::Key),
            (0..3i64).prop_map(Held::Button),
        ]
    }

    fn event() -> impl Strategy<Value = Event> {
        prop_oneof![
            (held(), any::<bool>()).prop_map(|(what, repeat)| Event::Down { what, repeat }),
            held().prop_map(Event::Up),
            (select(vec![LEFT_COMMAND, RIGHT_COMMAND, 56, 60]), any::<bool>())
                .prop_map(|(key, flag)| Event::Modifier { key, flag }),
            Just(Event::Other),
        ]
    }

    fn steps() -> impl Strategy<Value = Vec<Step>> {
        vec((weighted(0.95, event()), 0..3000u64), 0..60)
    }

    /// Six presses of either Command key, each in time after the one before.
    fn way_out() -> impl Strategy<Value = Vec<(u64, i64)>> {
        vec((0..PRESS_GAP.as_millis() as u64, select(vec![LEFT_COMMAND, RIGHT_COMMAND])), PRESSES as usize)
    }

    impl Bench {
        /// Returns whether the event was kept from the apps. Nothing is sent for a pause.
        fn step(&mut self, (event, millis): Step) -> Option<bool> {
            self.now += Duration::from_millis(millis);
            if event.is_none() {
                self.gate.held.clear();
            }
            event.map(|event| self.send(event))
        }

        fn leave(&mut self, presses: Vec<(u64, i64)>) {
            for key in [LEFT_COMMAND, RIGHT_COMMAND] {
                if self.gate.held.contains(&Held::Key(key)) {
                    self.send(Event::Modifier { key, flag: false });
                }
            }
            for (millis, key) in presses {
                if self.gate.locked {
                    self.command(millis, key);
                }
            }
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]

        #[test]
        fn six_presses_unlock_after_anything(before in steps(), presses in way_out()) {
            let mut bench = Bench::new();
            for step in before {
                bench.step(step);
            }
            bench.leave(presses);
            prop_assert!(!bench.gate.locked);
        }

        #[test]
        fn new_presses_reach_apps_after_the_lock(
            before in steps(),
            presses in way_out(),
            after in steps(),
            what in held(),
            modifier in select(vec![LEFT_COMMAND, RIGHT_COMMAND, 56, 60]),
        ) {
            let mut bench = Bench::new();
            for step in before {
                bench.step(step);
            }
            bench.leave(presses);
            for step in after {
                bench.step(step);
            }
            let press = Event::Down { what, repeat: false };
            prop_assert!(!bench.send(press));
            // One that is still recorded as held looks like its release while the other side is down.
            if !bench.gate.held.contains(&Held::Key(modifier)) {
                let press = Event::Modifier { key: modifier, flag: true };
                prop_assert!(!bench.send(press));
            }
        }

        #[test]
        fn only_releases_from_before_the_lock_pass(steps in steps()) {
            let mut bench = Bench::new();
            for step in steps {
                if !bench.gate.locked {
                    break;
                }
                let held = bench.gate.held.clone();
                if bench.step(step) == Some(false) {
                    let released = match step.0 {
                        Some(Event::Up(what)) => Some(what),
                        Some(Event::Modifier { key, flag: false }) => Some(Held::Key(key)),
                        _ => None,
                    };
                    prop_assert!(released.is_some_and(|what| !held.contains(&what)), "{:?} passed", step.0);
                }
            }
        }
    }

    const Q: Held = Held::Key(12);
    const PRESS_Q: Event = Event::Down { what: Q, repeat: false };
    const REPEAT_Q: Event = Event::Down { what: Q, repeat: true };

    #[test]
    fn six_quick_presses_of_either_command_key_unlock() {
        let mut bench = Bench::new();
        for press in 0..6 {
            assert!(bench.gate.locked);
            assert_eq!(bench.command(1900, if press % 2 == 0 { LEFT_COMMAND } else { RIGHT_COMMAND }), [true, true]);
        }
        assert!(!bench.gate.locked);
        assert!(!bench.send(PRESS_Q) && !bench.send(Event::Other) && !bench.send(Event::Up(Q)));
    }

    #[test]
    fn slow_presses_and_other_keys_start_the_count_again() {
        let mut bench = Bench::new();
        for _ in 0..12 {
            bench.command(2000, LEFT_COMMAND);
        }
        bench.commands(4);
        assert!(bench.send(PRESS_Q) && bench.send(Event::Up(Q)));
        bench.commands(5);
        assert!(bench.gate.locked);
        bench.commands(1);
        assert!(!bench.gate.locked);
    }

    #[test]
    fn a_key_held_down_through_the_end_stays_silent_until_its_release() {
        let mut bench = Bench::new();
        assert!(bench.send(PRESS_Q));
        bench.commands(5);
        assert!(bench.send(REPEAT_Q));
        bench.commands(1);
        assert!(!bench.gate.locked);
        assert!(bench.send(REPEAT_Q) && bench.send(Event::Up(Q)));
        assert!(!bench.send(PRESS_Q));
    }

    #[test]
    fn a_key_whose_release_got_lost_works_again_after_the_lock() {
        let mut bench = Bench::new();
        assert!(bench.send(PRESS_Q));
        bench.commands(6);
        assert!(!bench.send(PRESS_Q) && !bench.send(Event::Up(Q)));
        assert!(bench.gate.held.is_empty());
    }

    #[test]
    fn a_pause_of_the_tap_does_not_lose_the_sixth_release() {
        let mut bench = Bench::new();
        bench.commands(5);
        assert!(bench.send(Event::Modifier { key: LEFT_COMMAND, flag: true }));
        bench.gate.held.clear();
        assert!(bench.send(Event::Modifier { key: LEFT_COMMAND, flag: false }));
        assert!(!bench.gate.locked);
    }

    #[test]
    fn what_was_down_before_the_lock_can_be_released() {
        let mut bench = Bench::new();
        assert!(!bench.send(Event::Up(Held::Button(0))));
        assert!(!bench.send(Event::Modifier { key: LEFT_COMMAND, flag: false }));
        assert!(bench.send(REPEAT_Q));
        assert!(!bench.send(Event::Up(Q)));
    }

    #[test]
    fn the_second_command_key_does_not_hide_a_release() {
        let mut bench = Bench::new();
        assert!(bench.send(Event::Modifier { key: LEFT_COMMAND, flag: true }));
        assert!(bench.send(Event::Modifier { key: RIGHT_COMMAND, flag: true }));
        assert!(bench.send(Event::Modifier { key: LEFT_COMMAND, flag: true }));
        assert_eq!(bench.gate.held, [Held::Key(RIGHT_COMMAND)]);
    }
}
