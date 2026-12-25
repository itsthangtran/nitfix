//! The lists behind the Recent Items menu, through the service that owns them. Apps that show the
//! menu learn about a change at once, which they do not when the files of the lists disappear.

use anyhow::{Result, bail};
use objc2_core_foundation::CFRetained;
use std::{ffi::c_void, ptr::NonNull};

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    static kLSSharedFileListRecentApplicationItems: *const c_void;
    static kLSSharedFileListRecentDocumentItems: *const c_void;
    static kLSSharedFileListRecentServerItems: *const c_void;
    static kLSSharedFileListRecentHostItems: *const c_void;
    fn LSSharedFileListCreate(allocator: *const c_void, kind: *const c_void, options: *const c_void) -> *mut c_void;
    fn LSSharedFileListRemoveAllItems(list: *mut c_void) -> i32;
}

/// Empties the lists of apps, documents and servers. Tries every list before it reports a problem.
pub fn clear() -> Result<()> {
    let kinds = unsafe {
        [
            kLSSharedFileListRecentApplicationItems,
            kLSSharedFileListRecentDocumentItems,
            kLSSharedFileListRecentServerItems,
            kLSSharedFileListRecentHostItems,
        ]
    };
    let failed = kinds.into_iter().filter(|kind| !empty(*kind)).count();
    if failed > 0 {
        bail!("{failed} of the recent items lists could not be cleared");
    }
    Ok(())
}

fn empty(kind: *const c_void) -> bool {
    unsafe {
        let list = LSSharedFileListCreate(std::ptr::null(), kind, std::ptr::null());
        let Some(list) = NonNull::new(list) else { return false };
        // Releases the list, which is an ordinary Core Foundation object.
        let list = CFRetained::<objc2_core_foundation::CFType>::from_raw(list.cast());
        LSSharedFileListRemoveAllItems(CFRetained::as_ptr(&list).as_ptr().cast()) == 0
    }
}
