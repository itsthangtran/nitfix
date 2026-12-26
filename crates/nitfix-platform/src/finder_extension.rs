//! The switch of the app's own Finder extension in System Settings.

use crate::main_thread;
use anyhow::Result;
use objc2::{class, msg_send};

#[link(name = "FinderSync", kind = "framework")]
unsafe extern "C" {}

/// Whether the person turned the extension on.
pub fn is_enabled() -> Result<bool> {
    main_thread::call(|| unsafe { msg_send![class!(FIFinderSyncController), isExtensionEnabled] })
}

/// Opens the place in System Settings where the extension can be turned on.
pub fn show_settings() -> Result<()> {
    main_thread::call(|| unsafe { msg_send![class!(FIFinderSyncController), showExtensionManagementInterface] })
}
