//! Unified logging under subsystem `io.github.itsthangtran.nitfix`. Messages are public, so
//! never log clipboard text, file contents or typed keys.

use std::{
    ffi::{CStr, CString, c_char, c_void},
    fmt::Display,
    sync::OnceLock,
};

const SUBSYSTEM: &CStr = c"io.github.itsthangtran.nitfix";

#[derive(Clone, Copy)]
#[repr(u8)]
enum Level {
    Info = 0x01,
    Error = 0x10,
}

unsafe extern "C" {
    static __dso_handle: u8;
    fn os_log_create(subsystem: *const c_char, category: *const c_char) -> *mut c_void;
    fn os_log_type_enabled(log: *mut c_void, level: u8) -> bool;
    fn _os_log_impl(
        dso: *const c_void,
        log: *mut c_void,
        level: u8,
        format: *const c_char,
        buffer: *const u8,
        size: u32,
    );
}

// os_log only resolves format strings that live in this section.
#[unsafe(link_section = "__TEXT,__oslogstring,cstring_literals")]
static FORMAT: [u8; 11] = *b"%{public}s\0";

struct Handle(*mut c_void);

// SAFETY: Any thread may log to an `os_log_t`, and this one is never released.
unsafe impl Send for Handle {}
// SAFETY: As above. The pointer is only passed to the log functions, never read or written here.
unsafe impl Sync for Handle {}

static LOG: OnceLock<Handle> = OnceLock::new();

pub fn info(message: impl Display) {
    write(Level::Info, &message);
}

pub fn error(message: impl Display) {
    write(Level::Error, &message);
}

fn write(level: Level, message: &dyn Display) {
    // SAFETY: Both strings are static and end in NUL. The result is kept for the life of the process.
    let log = LOG.get_or_init(|| Handle(unsafe { os_log_create(SUBSYSTEM.as_ptr(), c"app".as_ptr()) })).0;
    // SAFETY: `log` is from `os_log_create`, and `Level` holds the values of `os_log_type_t`.
    if !unsafe { os_log_type_enabled(log, level as u8) } {
        return;
    }
    let text = CString::new(message.to_string().replace('\0', " ")).unwrap_or_default();
    // Layout clang emits for one `%{public}s`: flags (non-scalar), item count, item type
    // (string | public), item size, then the pointer.
    let mut buffer = [0u8; 12];
    buffer[..4].copy_from_slice(&[0x02, 1, 0x22, 8]);
    buffer[4..].copy_from_slice(&(text.as_ptr() as usize).to_ne_bytes());
    // SAFETY: The types are those of os/log.h. `buffer` has the layout described above, for the one
    // string that `FORMAT` asks for, and is read byte by byte, so the pointer in it needs no alignment.
    // `text` lives through the call, which copies it. Only the address of `__dso_handle` is used.
    unsafe {
        _os_log_impl(
            (&raw const __dso_handle).cast(),
            log,
            level as u8,
            FORMAT.as_ptr().cast(),
            buffer.as_ptr(),
            buffer.len() as u32,
        );
    }
}
