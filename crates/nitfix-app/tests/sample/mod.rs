//! A window with everything turned on and allowed, and an option of each type.

use nitfix_app::{
    hotkey,
    ui::{Command, State},
};
use nitfix_core::{
    CATALOG, FeatureId, Permission,
    ipc::FeatureState,
    settings::{Control, OptionSpec},
};
use serde_json::{Value, json};
use std::sync::Arc;

pub fn features(enabled: bool) -> Arc<Vec<FeatureState>> {
    let mut features: Vec<_> = CATALOG
        .iter()
        .map(|entry| FeatureState {
            id: entry.id,
            enabled,
            hotkey: None,
            options: Value::Null,
            specs: Vec::new(),
            problem: None,
        })
        .collect();
    let formats = [("hex", "Hex"), ("rgb", "RGB"), ("oklch", "OKLCH")];
    let color = &mut features[FeatureId::PickColor as usize];
    color.hotkey = hotkey::parse("cmd+alt+c").ok();
    color.options = json!({"kept": 1});
    color.specs = vec![OptionSpec {
        key: "format".into(),
        label: "Copy as".into(),
        control: Control::Choice {
            default: "hex".into(),
            choices: formats.map(|(value, label)| (value.into(), label.into())).into(),
        },
    }];
    let quit = &mut features[FeatureId::QuitOnLastWindow as usize];
    quit.options = json!({"excluded-apps": ["com.apple.TextEdit"]});
    quit.specs = vec![OptionSpec {
        key: "excluded-apps".into(),
        label: "Never quit these apps".into(),
        control: Control::AppList,
    }];
    Arc::new(features)
}

pub fn state(send: impl Fn(Command) + 'static) -> State {
    let mut state = State::new(false, send);
    state.set_features(features(true));
    state.set_access(vec![Permission::Accessibility, Permission::ScreenRecording, Permission::Automation], true);
    state.name_apps(vec![("com.apple.TextEdit".into(), "TextEdit".into())]);
    state
}

/// Before the first choice, with nothing allowed yet.
pub fn first_run(send: impl Fn(Command) + 'static) -> State {
    let mut state = State::new(true, send);
    state.set_features(features(false));
    state.set_access(Vec::new(), false);
    state
}
