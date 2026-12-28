//! The Swift side of the app: menu bar icon, windows and the login item. See `apple/UI`.
//!
//! Text is JSON in both directions. Swift sends one event and gets the new model as the answer, so
//! a switch never shows an old state in between.

use crate::{log, main_thread};
use std::{
    ffi::{CStr, CString, c_char},
    panic::{AssertUnwindSafe, catch_unwind},
    ptr,
    sync::OnceLock,
};

type Handler = Box<dyn Fn(&str) -> String + Send + Sync>;

static HANDLER: OnceLock<Handler> = OnceLock::new();

unsafe extern "C" {
    fn nitfix_ui_run(event: extern "C" fn(*const c_char) -> *mut c_char);
    fn nitfix_ui_show(model: *const c_char);
    fn nitfix_login_status() -> i32;
    fn nitfix_login_set(on: bool) -> *mut c_char;
    fn nitfix_login_settings();
}

/// Swift frees the answer. Null means that nothing changed.
extern "C" fn event(text: *const c_char) -> *mut c_char {
    let answer = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Only `call` in Bridge.swift calls this, from inside `withCString`, which keeps the
        // text and its NUL alive until we return.
        let text = unsafe { CStr::from_ptr(text) }.to_str().ok()?;
        CString::new(HANDLER.get()?(text)).ok()
    }));
    match answer {
        // SAFETY: `model` ends in NUL and lives through the call. The copy is from `malloc`, so Swift may
        // `free` it.
        Ok(Some(model)) => unsafe { libc::strdup(model.as_ptr()) },
        Ok(None) => ptr::null_mut(),
        Err(_) => {
            log::error("an event of the window panicked");
            ptr::null_mut()
        }
    }
}

/// Shows the app and handles its events on the main thread. Call it once, from the main thread. It
/// does not return: quitting ends the process after the last event.
pub fn run(handler: impl Fn(&str) -> String + Send + Sync + 'static) {
    if HANDLER.set(Box::new(handler)).is_ok() {
        // SAFETY: Bridge.swift defines it with this type. It ends the process when not on the main
        // thread, and `event` is a function, so it stays valid for as long as Swift keeps it.
        unsafe { nitfix_ui_run(event) }
    }
}

/// Shows what `model` returns by the time the main thread gets to it.
pub fn update(model: impl FnOnce() -> String + Send + 'static) {
    main_thread::run(move || {
        if let Ok(model) = CString::new(model()) {
            // SAFETY: Bridge.swift defines it with this type. This is the main thread, as it checks, and
            // it copies the text, which ends in NUL, before it returns.
            unsafe { nitfix_ui_show(model.as_ptr()) }
        }
    });
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoginItem {
    #[default]
    Off,
    On,
    /// Registered, but the person has to allow it in System Settings.
    NeedsApproval,
}

pub fn login_item() -> LoginItem {
    // SAFETY: LoginItem.swift defines it with this type, not bound to the main actor.
    match unsafe { nitfix_login_status() } {
        1 => LoginItem::On,
        2 => LoginItem::NeedsApproval,
        _ => LoginItem::Off,
    }
}

/// The error is the text macOS gives.
pub fn set_login_item(on: bool) -> Result<(), String> {
    // SAFETY: LoginItem.swift defines it with this type, not bound to the main actor.
    let error = unsafe { nitfix_login_set(on) };
    if error.is_null() {
        return Ok(());
    }
    // SAFETY: Not null, so it is a string that Swift made with `strdup` and left to us.
    let text = unsafe { CStr::from_ptr(error) }.to_string_lossy().into_owned();
    // SAFETY: `strdup` memory is from `malloc`. We own it, and `text` is a copy.
    unsafe { libc::free(error.cast()) };
    Err(text)
}

pub fn open_login_settings() {
    // SAFETY: LoginItem.swift defines it with this type, not bound to the main actor.
    unsafe { nitfix_login_settings() }
}
