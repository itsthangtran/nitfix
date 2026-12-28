//! Looks up undocumented symbols at run time so a missing one is an error, not a launch crash.

use anyhow::{Result, anyhow};
use std::ffi::{CStr, c_void};
use std::ptr::NonNull;

/// Finds `name`, loading `library` first when given. The library stays loaded.
/// Turning the address into a function needs `unsafe`, so wrap each use in this crate.
pub(crate) fn symbol(library: Option<&CStr>, name: &CStr) -> Result<NonNull<c_void>> {
    let handle = match library {
        Some(path) => {
            // SAFETY: The path ends in NUL. Loading runs the library's own start code, and callers name
            // only frameworks of the system, which expect to be loaded at any time.
            let handle = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_LAZY) };
            if handle.is_null() {
                return Err(anyhow!("{} is not available on this macOS version", path.to_string_lossy()));
            }
            handle
        }
        None => libc::RTLD_DEFAULT,
    };
    // SAFETY: The handle is `RTLD_DEFAULT` or a library that was loaded and is never closed, so the
    // address stays valid too. The name ends in NUL.
    NonNull::new(unsafe { libc::dlsym(handle, name.as_ptr()) })
        .ok_or_else(|| anyhow!("{} is not available on this macOS version", name.to_string_lossy()))
}

#[cfg(test)]
mod tests {
    use super::symbol;

    #[test]
    fn missing_symbols_and_libraries_are_errors() {
        assert!(symbol(None, c"NitfixNoSuchSymbol").is_err());
        assert!(symbol(Some(c"/nitfix/none.dylib"), c"open").is_err());
        assert!(symbol(None, c"open").is_ok());
    }
}
