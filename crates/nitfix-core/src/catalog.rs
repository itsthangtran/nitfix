use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Group {
    Finder,
    Windows,
    Dock,
    Apps,
    Keyboard,
    ScreenCapture,
    Screenshots,
    Audio,
    Clipboard,
    Utilities,
    Pointer,
    MenuBar,
    Notifications,
    Sharing,
    Files,
    Toggles,
    AppleApps,
    System,
    FinderMenu,
    Services,
    Shortcuts,
}

/// How a person reaches the feature.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// Runs in the background while its switch is on.
    Behavior,
    /// Runs once from the menu, a hotkey, or IPC.
    Action,
    FinderItem,
    Service,
    Intent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Permission {
    Accessibility,
    ScreenRecording,
    FullDiskAccess,
    Automation,
    Microphone,
    Notifications,
}

/// Where the feature can be proven.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Lane {
    Vm,
    Hardware,
}

#[derive(Debug)]
pub struct Descriptor {
    pub id: FeatureId,
    pub slug: &'static str,
    pub group: Group,
    pub title: &'static str,
    pub detail: &'static str,
    pub kind: Kind,
    pub needs: &'static [Permission],
    pub lane: Lane,
}

include!(concat!(env!("OUT_DIR"), "/catalog.rs"));

impl FeatureId {
    pub fn descriptor(self) -> &'static Descriptor {
        &CATALOG[self as usize]
    }

    pub fn slug(self) -> &'static str {
        self.descriptor().slug
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        CATALOG.iter().find(|entry| entry.slug == slug).map(|entry| entry.id)
    }
}
