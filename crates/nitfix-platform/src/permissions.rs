//! Checks, requests and settings panes for the permissions features declare in `needs`.

use crate::{apps, log, system_strings};
use anyhow::{Result, bail};
use nitfix_core::Permission;
use objc2_application_services::{AXIsProcessTrusted, AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt};
use objc2_core_foundation::{CFBoolean, CFDictionary};
use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
use objc2_core_services::AEDeterminePermissionToAutomateTarget;
use objc2_foundation::{NSAppleEventDescriptor, NSString};
use std::{path::Path, sync::LazyLock};

pub const ALL: [Permission; 3] = [Permission::Accessibility, Permission::ScreenRecording, Permission::Automation];

/// Never prompts. `Automation` means control of Finder.
pub fn check(permission: Permission) -> bool {
    match permission {
        // SAFETY: Takes nothing and only asks the system about this process.
        Permission::Accessibility => unsafe { AXIsProcessTrusted() },
        Permission::ScreenRecording => CGPreflightScreenCaptureAccess(),
        Permission::Automation => automation("com.apple.finder", false).unwrap_or(false),
    }
}

/// Shows the system prompt, or the settings pane when the system has no prompt for it.
/// Returns at once; poll [`check`] for the answer.
pub fn request(permission: Permission) -> Result<()> {
    match permission {
        Permission::Accessibility => {
            // SAFETY: A constant that HIServices sets before our code runs and never changes.
            let options = CFDictionary::from_slices(&[unsafe { kAXTrustedCheckOptionPrompt }], &[CFBoolean::new(true)]);
            // SAFETY: The one key is a string that AXUIElement.h pairs with a `CFBoolean`, as here.
            unsafe { AXIsProcessTrustedWithOptions(Some(options.as_opaque())) };
        }
        Permission::ScreenRecording => {
            CGRequestScreenCaptureAccess();
        }
        Permission::Automation => {
            // Blocks until the user answers.
            std::thread::Builder::new().name("nitfix-permission".into()).spawn(|| {
                if let Err(error) = automation("com.apple.finder", true) {
                    log::error(format_args!("automation request failed: {error}"));
                }
            })?;
        }
    }
    Ok(())
}

/// What System Settings calls the pane, when that is not the usual name. Accessibility is "Device Control and Data
/// Access" in macOS 27.2.1 and "System & App Protection Override" in 27.3, so only the running system knows.
pub fn settings_name(permission: Permission) -> Option<&'static str> {
    static NAME: LazyLock<Option<String>> = LazyLock::new(|| {
        let table = "/System/Library/ExtensionKit/Extensions/SecurityPrivacyExtension.appex/Contents/Resources/Localizable.loctable";
        system_strings::shown(Path::new(table), "ACCESSIBILITY").filter(|name| name != "Accessibility")
    });
    if permission == Permission::Accessibility { NAME.as_deref() } else { None }
}

/// Opens the exact System Settings pane.
pub fn open_settings(permission: Permission) -> Result<()> {
    let anchor = match permission {
        Permission::Accessibility => "Privacy_Accessibility",
        Permission::ScreenRecording => "Privacy_ScreenCapture",
        Permission::Automation => "Privacy_Automation",
    };
    apps::open_url(&format!("x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?{anchor}"))
}

/// Whether this app may send Apple events to `bundle`, which must be running. With `ask`, blocks
/// on the system prompt, so call it from a worker thread.
fn automation(bundle: &str, ask: bool) -> Result<bool> {
    const ANY: u32 = u32::from_be_bytes(*b"****");
    const DENIED: i32 = -1743;
    const NEEDS_CONSENT: i32 = -1744;
    const NOT_RUNNING: i32 = -600;
    let target = NSAppleEventDescriptor::descriptorWithBundleIdentifier(&NSString::from_str(bundle));
    let address = target.aeDesc();
    if address.is_null() {
        bail!("{bundle} cannot be addressed");
    }
    // SAFETY: Not null. The address points into `target`, which lives until this function returns.
    match unsafe { AEDeterminePermissionToAutomateTarget(address, ANY, ANY, ask) } {
        0 => Ok(true),
        DENIED | NEEDS_CONSENT => Ok(false),
        NOT_RUNNING => bail!("{bundle} is not running"),
        status => bail!("Checking automation of {bundle} failed ({status})"),
    }
}
