//! Everything on screen, as the data Swift draws.

use super::{
    menu::{MenuRow, menu},
    names,
    state::{Need, Screen, State},
};
use crate::hotkey;
use nitfix_core::{
    Group, Kind,
    ipc::FeatureState,
    settings::{Control, Hotkey, OptionSpec},
};
use nitfix_platform::ui::LoginItem;
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub screen: &'static str,
    pub fixes: Vec<Section>,
    pub actions: Vec<Section>,
    pub finder: Vec<Section>,
    pub needs: Vec<NeedRow>,
    pub login: bool,
    /// Launch at login as selected on the first screen.
    pub choose_login: bool,
    pub login_needs_approval: bool,
    /// One message about something that went wrong, until the person has seen it.
    pub notice: Option<String>,
    pub menu: Vec<Vec<MenuRow>>,
    pub version: &'static str,
}

#[derive(Debug, Serialize)]
pub struct Section {
    pub title: &'static str,
    pub note: Option<&'static str>,
    pub rows: Vec<Row>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub id: &'static str,
    pub title: &'static str,
    pub detail: &'static str,
    /// On the first screen: selected.
    pub on: bool,
    pub experimental: bool,
    pub problem: Option<String>,
    pub takes_shortcut: bool,
    pub shortcut: Option<Shortcut>,
    pub options: Vec<OptionRow>,
}

#[derive(Debug, Serialize)]
pub struct OptionRow {
    #[serde(flatten)]
    pub spec: OptionSpec,
    pub value: Value,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Shortcut {
    /// Such as `⌥⌘C`.
    pub text: String,
    /// The character AppKit compares, with the modifiers next to it.
    pub key: char,
    pub command: bool,
    pub shift: bool,
    pub option: bool,
    pub control: bool,
}

impl Shortcut {
    pub fn new(hotkey: Hotkey) -> Option<Self> {
        let mods = hotkey.mods;
        Some(Self {
            text: hotkey::symbols(hotkey)?,
            key: hotkey::character(hotkey.key)?,
            command: mods.command,
            shift: mods.shift,
            option: mods.option,
            control: mods.control,
        })
    }
}

#[derive(Debug, Serialize)]
pub struct NeedRow {
    pub id: Need,
    pub name: &'static str,
    pub reason: String,
    pub on: bool,
}

impl State {
    pub fn model(&self) -> Model {
        let (screen, chosen, choose_login) = match &self.screen {
            Screen::Welcome { fixes, login } => ("welcome", Some(fixes), *login),
            Screen::Access => ("access", None, false),
            Screen::Settings => ("settings", None, false),
        };
        let rows = |shown: &dyn Fn(&FeatureState) -> bool| {
            let shown = self.features.iter().filter(|state| shown(state));
            shown
                .map(|state| self.row(state, chosen.map_or(state.enabled, |chosen| chosen.contains(&state.id))))
                .collect()
        };
        let group = |title, note, group| Section {
            title,
            note: Some(note),
            rows: rows(&|state| state.id.descriptor().group == group),
        };
        let fixes = names::FIXES.map(|title| Section {
            title,
            note: None,
            rows: rows(&|state| state.id.descriptor().group == Group::Fixes && names::fix_section(state.id) == title),
        });
        let note = "A switch puts the item in the menu of the Nitfix icon. Click it there, or give it a shortcut.";
        Model {
            screen,
            fixes: fixes.into(),
            actions: vec![
                Section { note: None, ..group("Menu bar", note, Group::MenuBar) },
                group("Screen", note, Group::ScreenCapture),
            ],
            finder: vec![group(
                "Finder menu",
                "Right-click a file, a folder or an empty place in Finder to use these.",
                Group::FinderMenu,
            )],
            needs: self.needs().into_iter().map(|need| self.need_row(need)).collect(),
            login: self.is_registered(),
            choose_login,
            login_needs_approval: self.login == LoginItem::NeedsApproval,
            notice: self.notice.clone(),
            menu: menu(&self.features, &self.on),
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    fn need_row(&self, need: Need) -> NeedRow {
        let (name, reason) = match need.permission() {
            Some(permission) => (names::permission(permission), names::permission_reason(permission)),
            None => ("Finder extension", "Shows the Nitfix items when you right-click in Finder.".into()),
        };
        NeedRow { id: need, name, reason, on: self.has(need) }
    }
}

impl State {
    fn row(&self, state: &FeatureState, on: bool) -> Row {
        let entry = state.id.descriptor();
        // The General tab explains a missing permission once.
        let explained = entry.needs.iter().any(|need| !self.has(Need::of(*need)));
        let options = state.specs.iter().map(|spec| OptionRow {
            spec: spec.clone(),
            value: option_value(&spec.control, state.options.get(&spec.key)),
        });
        Row {
            id: entry.slug,
            title: entry.title,
            detail: entry.detail,
            on,
            experimental: !crate::is_verified(entry.slug),
            problem: state.problem.clone().filter(|_| state.enabled && !explained),
            takes_shortcut: entry.kind == Kind::Action,
            shortcut: state.hotkey.and_then(Shortcut::new),
            options: options.collect(),
        }
    }
}

/// Swift relies on the type, so a value of another type in an edited file counts as unset.
fn option_value(control: &Control, saved: Option<&Value>) -> Value {
    match control {
        Control::Choice { default, .. } => saved.and_then(Value::as_str).unwrap_or(default).into(),
        Control::AppList => {
            saved.and_then(Value::as_array).into_iter().flatten().filter(|app| app.is_string()).cloned().collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::state::tests::settings;
    use nitfix_core::CATALOG;
    use serde_json::json;

    #[test]
    fn every_feature_is_shown_in_exactly_one_place() {
        let model = settings().model();
        let sections = model.fixes.iter().chain(&model.actions).chain(&model.finder);
        let mut shown: Vec<_> = sections.flat_map(|section| &section.rows).map(|row| row.id).collect();
        shown.sort_unstable();
        let mut all: Vec<_> = CATALOG.iter().map(|entry| entry.slug).collect();
        all.sort_unstable();
        assert_eq!(shown, all);
    }

    #[test]
    fn options_show_the_saved_value_or_the_default() {
        let model = serde_json::to_value(settings().model()).unwrap();
        let color = &model["actions"][1]["rows"][2];
        assert_eq!(color["shortcut"]["text"], "⌥⌘C");
        assert_eq!(color["options"][0]["value"], "hex");
        assert_eq!(color["options"][0]["control"]["type"], "choice");
        assert_eq!(model["fixes"][1]["rows"][2]["options"][0]["value"], json!(["com.apple.TextEdit"]));
    }

    #[test]
    fn a_value_of_the_wrong_type_counts_as_unset() {
        let choice = Control::Choice { default: "hex".into(), choices: Vec::new() };
        assert_eq!(option_value(&choice, Some(&Value::Null)), "hex");
        assert_eq!(option_value(&choice, Some(&json!("rgb"))), "rgb");
        assert_eq!(option_value(&Control::AppList, Some(&json!([1, "a"]))), json!(["a"]));
        assert_eq!(option_value(&Control::AppList, Some(&json!(3))), json!([]));
    }
}
