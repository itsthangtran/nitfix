//! Checks, requests and settings panes for the permissions features declare in `needs`.

use crate::{apps, log, system_strings};
use anyhow::{Result, anyhow, bail};
use block2::RcBlock;
use nitfix_core::Permission;
use objc2::runtime::Bool;
use objc2_application_services::{AXIsProcessTrusted, AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt};
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
use objc2_core_foundation::{CFBoolean, CFDictionary};
use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
use objc2_core_services::AEDeterminePermissionToAutomateTarget;
use objc2_foundation::{NSAppleEventDescriptor, NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNNotificationSettings, UNUserNotificationCenter,
};
use std::{
    fs::File,
    path::Path,
    ptr::NonNull,
    sync::{LazyLock, mpsc},
    time::Duration,
};

pub const ALL: [Permission; 6] = [
    Permission::Accessibility,
    Permission::ScreenRecording,
    Permission::FullDiskAccess,
    Permission::Automation,
    Permission::Microphone,
    Permission::Notifications,
];

/// Never prompts. `Automation` means control of Finder; ask [`automation`] about other apps.
pub fn check(permission: Permission) -> bool {
    match permission {
        Permission::Accessibility => unsafe { AXIsProcessTrusted() },
        Permission::ScreenRecording => CGPreflightScreenCaptureAccess(),
        // Only a process with Full Disk Access may open this file, and trying never prompts.
        // The one in the home folder moved to a protected container in macOS 27.
        Permission::FullDiskAccess => File::open("/Library/Application Support/com.apple.TCC/TCC.db").is_ok(),
        Permission::Automation => automation("com.apple.finder", false).unwrap_or(false),
        Permission::Microphone => unsafe {
            AVMediaTypeAudio.is_some_and(|audio| {
                AVCaptureDevice::authorizationStatusForMediaType(audio) == AVAuthorizationStatus::Authorized
            })
        },
        Permission::Notifications => notifications_allowed(),
    }
}

/// Shows the system prompt, or the settings pane when the system has no prompt for it.
/// Returns at once; poll [`check`] for the answer.
pub fn request(permission: Permission) -> Result<()> {
    match permission {
        Permission::Accessibility => {
            let options = CFDictionary::from_slices(&[unsafe { kAXTrustedCheckOptionPrompt }], &[CFBoolean::new(true)]);
            unsafe { AXIsProcessTrustedWithOptions(Some(options.as_opaque())) };
        }
        Permission::ScreenRecording => {
            CGRequestScreenCaptureAccess();
        }
        Permission::FullDiskAccess => open_settings(permission)?,
        Permission::Automation => {
            // Blocks until the user answers.
            std::thread::Builder::new().name("nitfix-permission".into()).spawn(|| {
                if let Err(error) = automation("com.apple.finder", true) {
                    log::error(format_args!("automation request failed: {error}"));
                }
            })?;
        }
        Permission::Microphone => {
            let audio = unsafe { AVMediaTypeAudio }.ok_or_else(|| anyhow!("Microphone access is not available"))?;
            let done = RcBlock::new(|_: Bool| {});
            unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(audio, &done) };
        }
        Permission::Notifications => {
            let done = RcBlock::new(|_: Bool, _: *mut NSError| {});
            center()?.requestAuthorizationWithOptions_completionHandler(
                UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
                &done,
            );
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
        Permission::FullDiskAccess => "Privacy_AllFiles",
        Permission::Automation => "Privacy_Automation",
        Permission::Microphone => "Privacy_Microphone",
        Permission::Notifications => {
            return apps::open_url(
                "x-apple.systempreferences:com.apple.Notifications-Settings.extension?id=io.github.itsthangtran.nitfix",
            );
        }
    };
    apps::open_url(&format!("x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?{anchor}"))
}

/// Whether this app may send Apple events to `bundle`, which must be running. With `ask`, blocks
/// on the system prompt, so call it from a worker thread.
pub fn automation(bundle: &str, ask: bool) -> Result<bool> {
    const ANY: u32 = u32::from_be_bytes(*b"****");
    const DENIED: i32 = -1743;
    const NEEDS_CONSENT: i32 = -1744;
    const NOT_RUNNING: i32 = -600;
    let target = NSAppleEventDescriptor::descriptorWithBundleIdentifier(&NSString::from_str(bundle));
    let address = target.aeDesc();
    if address.is_null() {
        bail!("{bundle} cannot be addressed");
    }
    match unsafe { AEDeterminePermissionToAutomateTarget(address, ANY, ANY, ask) } {
        0 => Ok(true),
        DENIED | NEEDS_CONSENT => Ok(false),
        NOT_RUNNING => bail!("{bundle} is not running"),
        status => bail!("Checking automation of {bundle} failed ({status})"),
    }
}

/// The notification center aborts a process that is not an app bundle.
fn center() -> Result<objc2::rc::Retained<UNUserNotificationCenter>> {
    if NSBundle::mainBundle().bundleIdentifier().is_none() {
        bail!("Notifications need the installed app");
    }
    Ok(UNUserNotificationCenter::currentNotificationCenter())
}

fn notifications_allowed() -> bool {
    let Ok(center) = center() else { return false };
    let (tx, rx) = mpsc::channel();
    let reply = RcBlock::new(move |settings: NonNull<UNNotificationSettings>| {
        let status = unsafe { settings.as_ref() }.authorizationStatus();
        let _ = tx.send(matches!(status, UNAuthorizationStatus::Authorized | UNAuthorizationStatus::Provisional));
    });
    center.getNotificationSettingsWithCompletionHandler(&reply);
    rx.recv_timeout(Duration::from_secs(1)).unwrap_or(false)
}
