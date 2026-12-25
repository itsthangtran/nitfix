//! Feature states that show every row and every option control.

use nitfix_app::{
    hotkey,
    ui::{Page, State},
};
use nitfix_core::{
    CATALOG, FeatureId, Permission,
    ipc::FeatureState,
    settings::{Control, OptionSpec},
};
use serde_json::{Value, json};
use std::sync::Arc;

pub const OPTIONS: FeatureId = FeatureId::DarkModeToggle;
/// On, but stopped by a missing permission.
pub const BLOCKED: FeatureId = FeatureId::FinderCutPaste;

fn spec(key: &str, label: &str, control: Control) -> OptionSpec {
    OptionSpec { key: key.into(), label: label.into(), control }
}

fn specs() -> Vec<OptionSpec> {
    let choices = [("ask", "Ask every time"), ("follow", "Follow the system"), ("never", "Never")];
    vec![
        spec("sound", "Play a sound", Control::Switch { default: true }),
        spec(
            "mode",
            "When an app has its own appearance",
            Control::Choice {
                default: "follow".into(),
                choices: choices.map(|(value, label)| (value.into(), label.into())).into(),
            },
        ),
        spec(
            "delay",
            "Wait before switching",
            Control::Number { default: 1.5, min: 0.0, max: 10.0, step: 0.5, unit: "s".into() },
        ),
        spec("label", "Text to show", Control::Text { default: "Dark mode".into() }),
        spec("folder", "Wallpaper folder", Control::Folder),
        spec("folders", "Folders to skip", Control::FolderList),
        spec("app", "Open afterwards", Control::App),
        spec("apps", "Apps that stay light", Control::AppList),
        spec("undo", "Hotkey to switch back", Control::Hotkey),
    ]
}

pub fn features() -> Vec<FeatureState> {
    CATALOG
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let mut state = FeatureState {
                id: entry.id,
                enabled: index % 5 == 0,
                hotkey: None,
                options: Value::Null,
                specs: Vec::new(),
                problem: None,
            };
            if entry.id == OPTIONS {
                state.enabled = true;
                state.hotkey = hotkey::parse("cmd+alt+d").ok();
                state.specs = specs();
                state.options = json!({
                    "folders": ["/Users/Shared/Projects", "/Library/Desktop Pictures"],
                    "app": "com.apple.TextEdit",
                    "apps": ["com.apple.Preview", "com.apple.iWork.Keynote"],
                });
            }
            if entry.id == FeatureId::ShortcutInspector {
                state.enabled = true;
            }
            if entry.id == BLOCKED {
                state.enabled = true;
                state.problem = Some("Nitfix needs the Accessibility permission to do this.".into());
            }
            state
        })
        .collect()
}

/// What the inspector answers for a combination that several parties react to.
pub const FINDING: &str = r#"{
    "combo": "⇧⌘4",
    "system": ["Save picture of selected area as a file"],
    "apps": [
        {"name": "Karabiner", "bundle": "org.pqrs.Karabiner", "path": "/Applications/Karabiner.app", "evidence": "tap"},
        {"name": "helper", "bundle": "", "path": "/usr/local/libexec/helper", "evidence": "likely"}
    ],
    "front": {"name": "TextEdit", "bundle": "com.apple.TextEdit", "path": "/System/Applications/TextEdit.app", "evidence": "front"},
    "own": true,
    "notes": ["The active app gets every key, so its own shortcuts are not listed.", "Apps opened after Detect are not included. Wait a moment between presses."]
}"#;

pub fn inspect(state: &mut State) {
    state.show(Page::ShortcutInspector);
    state.set_inspection(true, FINDING);
}

pub fn fill(state: &mut State) {
    state.set_features(Arc::new(features()));
    state.set_permissions(vec![
        (Permission::Accessibility, false),
        (Permission::ScreenRecording, true),
        (Permission::FullDiskAccess, false),
        (Permission::Automation, true),
        (Permission::Microphone, false),
        (Permission::Notifications, false),
    ]);
    state.name_apps(vec![
        ("com.apple.TextEdit".into(), "TextEdit".into()),
        ("com.apple.Preview".into(), "Preview".into()),
        ("com.apple.iWork.Keynote".into(), "Keynote".into()),
    ]);
}
