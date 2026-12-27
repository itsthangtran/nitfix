//! Human names for contract types, and where each feature is shown.

use nitfix_core::{FeatureId, Group, Permission};

/// The groups of the menu bar menu, in its order.
pub const ACTIONS: [Group; 2] = [Group::MenuBar, Group::ScreenCapture];

/// The sections of the Fixes tab.
pub const FIXES: [&str; 3] = ["Files and keys", "Windows and Dock", "Music and screenshots"];

/// The section of the Fixes tab that lists the fix.
pub fn fix_section(id: FeatureId) -> &'static str {
    match id {
        FeatureId::FinderCutPaste | FeatureId::OptionNNewFile | FeatureId::GuardCommandQ => FIXES[0],
        FeatureId::DockClickActiveApp
        | FeatureId::UnminimizeOnActivate
        | FeatureId::QuitOnLastWindow
        | FeatureId::GreenButtonFill => FIXES[1],
        _ => FIXES[2],
    }
}

/// The most needed permission comes first.
pub const PERMISSIONS: [Permission; 3] =
    [Permission::Accessibility, Permission::ScreenRecording, Permission::Automation];

pub fn permission(permission: Permission) -> &'static str {
    match permission {
        Permission::Accessibility => "Accessibility",
        Permission::ScreenRecording => "Screen recording",
        Permission::Automation => "Automation",
    }
}

pub fn permission_reason(permission: Permission) -> String {
    let reason = match permission {
        Permission::Accessibility => "Lets Nitfix react to keys and clicks, and change windows.",
        Permission::ScreenRecording => "Lets Nitfix read text and codes on the screen.",
        Permission::Automation => "Lets Nitfix make new files in Finder.",
    };
    match nitfix_platform::permissions::settings_name(permission) {
        Some(name) => format!("{reason} System Settings calls it “{name}”."),
        None => reason.into(),
    }
}
