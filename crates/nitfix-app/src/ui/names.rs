//! Human names for contract types.

use nitfix_core::{Group, Permission};

pub const GROUPS: [Group; 4] = [Group::Fixes, Group::ScreenCapture, Group::MenuBar, Group::FinderMenu];

pub fn group(group: Group) -> &'static str {
    match group {
        Group::Fixes => "Fixes",
        Group::ScreenCapture => "Screen",
        Group::MenuBar => "Menu bar",
        Group::FinderMenu => "Finder menu",
    }
}

/// Where to find the items of a group.
pub fn group_note(group: Group) -> &'static str {
    match group {
        Group::Fixes => "These work by themselves while they are on.",
        Group::ScreenCapture | Group::MenuBar => {
            "A switch puts the item in the menu of the Nitfix icon. Click it there to use it."
        }
        Group::FinderMenu => "Right-click a file, a folder or an empty place in Finder to use these.",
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
        Permission::Automation => "Lets Nitfix ask Finder and your terminal to do things.",
    };
    match nitfix_platform::permissions::settings_name(permission) {
        Some(name) => format!("{reason} System Settings calls it “{name}”."),
        None => reason.into(),
    }
}
