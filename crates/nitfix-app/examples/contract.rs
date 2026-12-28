//! The Rust half of `cargo xtask contract`, built with the app's own `State` and `Event`.
//!
//! `models` prints one model per line. `events` reads one event per line and fails when the app
//! would not understand it.

use anyhow::{Context, Result, bail, ensure};
use nitfix_app::{
    hotkey,
    ui::{Event, Model, ScreenName, State},
};
use nitfix_core::{
    CATALOG, FeatureId, Permission,
    ipc::FeatureState,
    settings::{Control, OptionSpec},
};
use nitfix_platform::ui::LoginItem;
use serde_json::{Map, Value, json};
use std::{collections::HashMap, io};

fn main() -> Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("models") => {
            for model in models()? {
                println!("{}", serde_json::to_string(&model)?);
            }
            Ok(())
        }
        Some("events") => read_events(&io::read_to_string(io::stdin())?),
        _ => bail!("say models or events"),
    }
}

/// Every screen. Together they give each optional field and each list a value.
fn models() -> Result<Vec<Model>> {
    [ScreenName::Welcome, ScreenName::Access, ScreenName::Settings].into_iter().map(model).collect()
}

/// A new screen fails to compile here until it has a sample. List it above too.
fn model(screen: ScreenName) -> Result<Model> {
    let state = match screen {
        ScreenName::Welcome => State::new(true, features(false).into()),
        ScreenName::Access => {
            let mut state = State::new(true, features(false).into());
            state.set_access(Vec::new());
            state.handle(Event::Confirm);
            state
        }
        ScreenName::Settings => {
            let mut shown = features(true);
            let color = &mut shown[FeatureId::PickColor as usize];
            color.hotkey = Some(hotkey::parse("cmd+alt+c")?);
            color.problem = Some("Something is in the way.".into());
            let mut state = State::new(false, shown.into());
            state.set_access(vec![Permission::Accessibility, Permission::ScreenRecording, Permission::Automation]);
            state.set_login(LoginItem::NeedsApproval);
            state.set_notice("Something went wrong.".into());
            state
        }
    };
    let model = state.model();
    ensure!(model.screen == screen, "the sample of {screen:?} shows {:?}", model.screen);
    Ok(model)
}

/// All features with their real options, in catalog order.
fn features(enabled: bool) -> Vec<FeatureState> {
    let mut specs: HashMap<_, _> =
        nitfix_engine::features().iter().map(|feature| (feature.id(), feature.option_specs())).collect();
    let state = |id| {
        let specs = specs.remove(&id).unwrap_or_default();
        FeatureState { id, enabled, hotkey: None, options: saved(&specs), specs, problem: None }
    };
    CATALOG.iter().map(|entry| entry.id).map(state).collect()
}

/// An app in every list, so the lists are not empty.
fn saved(specs: &[OptionSpec]) -> Value {
    let lists = specs.iter().filter(|spec| spec.control == Control::AppList);
    lists.map(|spec| (spec.key.clone(), json!(["com.apple.TextEdit"]))).collect::<Map<_, _>>().into()
}

fn read_events(lines: &str) -> Result<()> {
    let mut problems = Vec::new();
    for line in lines.lines() {
        match serde_json::from_str::<Event>(line) {
            Ok(event) => {
                let ignored = ignored(line, &event)?;
                problems.extend(ignored.iter().map(|key| format!("Rust ignores {key:?} in the Swift event {line}")));
            }
            Err(error) => problems.push(format!("Rust cannot read the Swift event {line}: {error}")),
        }
    }
    ensure!(problems.is_empty(), "{}", problems.join("\n"));
    Ok(())
}

/// The keys that change nothing when they are gone. Without this a renamed optional key passes, because
/// it reads as missing.
fn ignored(line: &str, event: &Event) -> Result<Vec<String>> {
    let fields: Map<String, Value> = serde_json::from_str(line).context("an event is an object")?;
    let read = format!("{event:?}");
    let unused = |key: &String| {
        let mut fields = fields.clone();
        fields.remove(key);
        serde_json::from_value::<Event>(fields.into()).is_ok_and(|event| format!("{event:?}") == read)
    };
    // Null and a missing key mean the same.
    let given = fields.iter().filter(|(_, value)| !value.is_null()).map(|(key, _)| key);
    Ok(given.filter(|key| unused(key)).cloned().collect())
}
