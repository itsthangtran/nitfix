//! File facts that `std` does not cover.

use std::{
    ffi::{CStr, CString},
    os::unix::ffi::OsStrExt,
    path::Path,
    ptr,
};

/// Whether the item itself, not a link's target, has the extended attribute.
fn has_attribute(path: &Path, name: &CStr) -> bool {
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else { return false };
    // SAFETY: Both strings end in NUL and live through the call. With size 0 nothing is written, and
    // the buffer may be null.
    unsafe { libc::getxattr(path.as_ptr(), name.as_ptr(), ptr::null_mut(), 0, 0, libc::XATTR_NOFOLLOW) >= 0 }
}

/// Whether a screenshot tool marked the file as a capture.
pub fn is_capture(path: &Path) -> bool {
    has_attribute(path, c"com.apple.metadata:kMDItemIsScreenCapture")
}

/// Whether the file came from the web or another Mac.
pub fn is_download(path: &Path) -> bool {
    has_attribute(path, c"com.apple.metadata:kMDItemWhereFroms")
}
