//! Human names for contract types.

use nitfix_core::{Group, Permission};

/// Sidebar order. Places other apps show Nitfix items come last.
pub const GROUPS: [Group; 21] = [
    Group::Finder,
    Group::Windows,
    Group::Dock,
    Group::Apps,
    Group::Keyboard,
    Group::Pointer,
    Group::MenuBar,
    Group::Audio,
    Group::Clipboard,
    Group::ScreenCapture,
    Group::Screenshots,
    Group::Notifications,
    Group::Sharing,
    Group::Files,
    Group::Toggles,
    Group::Utilities,
    Group::AppleApps,
    Group::System,
    Group::FinderMenu,
    Group::Services,
    Group::Shortcuts,
];

pub fn group(group: Group) -> &'static str {
    match group {
        Group::Finder => "Finder",
        Group::Windows => "Windows",
        Group::Dock => "Dock",
        Group::Apps => "Apps",
        Group::Keyboard => "Keyboard",
        Group::ScreenCapture => "Screen capture",
        Group::Screenshots => "Screenshots",
        Group::Audio => "Audio",
        Group::Clipboard => "Clipboard",
        Group::Utilities => "Utilities",
        Group::Pointer => "Mouse and trackpad",
        Group::MenuBar => "Menu bar",
        Group::Notifications => "Notifications",
        Group::Sharing => "Sharing",
        Group::Files => "Files",
        Group::Toggles => "Toggles",
        Group::AppleApps => "Apple apps",
        Group::System => "System",
        Group::FinderMenu => "Finder menu",
        Group::Services => "Services",
        Group::Shortcuts => "Shortcuts",
    }
}

/// What a group is for, where its place in macOS is not obvious.
pub fn group_note(group: Group) -> Option<&'static str> {
    match group {
        Group::FinderMenu => Some("These items appear when you right-click files or folders in Finder."),
        Group::Services => Some("These items appear in the Services menu of any app that shares text or files."),
        Group::Shortcuts => {
            Some("These actions are always available in the Shortcuts app. There is nothing to turn on.")
        }
        _ => None,
    }
}

pub const PERMISSIONS: [Permission; 6] = [
    Permission::Accessibility,
    Permission::ScreenRecording,
    Permission::FullDiskAccess,
    Permission::Automation,
    Permission::Microphone,
    Permission::Notifications,
];

pub fn permission(permission: Permission) -> &'static str {
    match permission {
        Permission::Accessibility => "Accessibility",
        Permission::ScreenRecording => "Screen recording",
        Permission::FullDiskAccess => "Full disk access",
        Permission::Automation => "Automation",
        Permission::Microphone => "Microphone",
        Permission::Notifications => "Notifications",
    }
}

/// `text`, followed by the name that System Settings uses for the permission when it is another one.
pub fn with_settings_name(text: &str, permission: Permission) -> String {
    match nitfix_platform::permissions::settings_name(permission) {
        Some(name) => format!("{}. System Settings calls it “{name}”.", text.trim_end_matches('.')),
        None => text.to_owned(),
    }
}

pub fn permission_reason(permission: Permission) -> &'static str {
    match permission {
        Permission::Accessibility => "Reads and moves windows, and reacts to keys, clicks and scrolling.",
        Permission::ScreenRecording => "Reads what is on screen to capture it or pick out its text, codes and colors.",
        Permission::FullDiskAccess => "Reads files and settings that macOS keeps private to other apps.",
        Permission::Automation => "Asks other apps, such as Finder or Mail, to do something for you.",
        Permission::Microphone => "Listens to the audio input for features that work with sound.",
        Permission::Notifications => "Shows you a result or a warning when no window is open.",
    }
}
