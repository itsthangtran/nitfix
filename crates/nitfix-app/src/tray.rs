//! The menu bar menu, built from plain feature state.

use crate::{hotkey, ui::names};
use nitfix_core::{FeatureId, Kind, ipc::FeatureState};
use rune::TrayItem;

/// Actions that only make sense on what this app shows, with its bundle id.
const CONTEXTUAL: &[(FeatureId, &str)] =
    &[(FeatureId::MailCopyLink, "com.apple.mail"), (FeatureId::NotesCopyLink, "com.apple.Notes")];

#[derive(Debug, PartialEq)]
pub enum Pick {
    Run(FeatureId),
    Settings,
    LaunchAtLogin,
    Quit,
}

impl Pick {
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "settings" => Some(Self::Settings),
            "launch-at-login" => Some(Self::LaunchAtLogin),
            "quit" => Some(Self::Quit),
            _ => id.strip_prefix("run:").and_then(FeatureId::from_slug).map(Self::Run),
        }
    }
}

/// Catalog order keeps each group together, so a heading goes in wherever the group changes.
pub fn menu(features: &[FeatureState], frontmost: Option<&str>, launch_at_login: bool) -> Vec<TrayItem> {
    let mut items = Vec::new();
    let enabled = || features.iter().filter(|state| state.enabled && state.id.descriptor().kind == Kind::Action);
    let needed_app = |id: FeatureId| CONTEXTUAL.iter().find(|(feature, _)| *feature == id).map(|(_, app)| *app);

    for state in enabled().filter(|state| needed_app(state.id).is_some_and(|app| Some(app) == frontmost)) {
        items.push(action(state));
    }
    let mut group = None;
    for state in enabled().filter(|state| needed_app(state.id).is_none()) {
        let next = state.id.descriptor().group;
        if group.replace(next) != Some(next) {
            if !items.is_empty() {
                items.push(TrayItem::Separator);
            }
            items.push(TrayItem::action("heading", names::group(next)).enabled(false));
        }
        items.push(action(state));
    }
    if !items.is_empty() {
        items.push(TrayItem::Separator);
    }
    items.push(TrayItem::action("settings", "Settings…"));
    items.push(TrayItem::check("launch-at-login", "Launch at login", launch_at_login));
    items.push(TrayItem::Separator);
    items.push(TrayItem::action("quit", "Quit Nitfix"));
    items
}

fn action(state: &FeatureState) -> TrayItem {
    let entry = state.id.descriptor();
    let item = TrayItem::action(format!("run:{}", entry.slug), entry.title);
    match state.hotkey.and_then(hotkey::to_shortcut) {
        Some(shortcut) => item.key_equivalent(shortcut),
        None => item,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nitfix_core::CATALOG;
    use serde_json::Value;

    fn on(id: FeatureId, hotkey: Option<&str>) -> FeatureState {
        FeatureState {
            id,
            enabled: true,
            hotkey: hotkey.map(|text| hotkey::parse(text).unwrap()),
            options: Value::Null,
            specs: Vec::new(),
            problem: None,
        }
    }

    fn picks(items: &[TrayItem]) -> Vec<Pick> {
        let id = |item: &TrayItem| match item {
            TrayItem::Action { id, .. } | TrayItem::Check { id, .. } => Pick::from_id(id),
            TrayItem::KeyEquivalent { item, .. } => match &**item {
                TrayItem::Action { id, .. } => Pick::from_id(id),
                _ => None,
            },
            _ => None,
        };
        items.iter().filter_map(id).collect()
    }

    #[test]
    fn mail_action_needs_mail_in_front() {
        let features = [on(FeatureId::MailCopyLink, None)];
        let run = Pick::Run(FeatureId::MailCopyLink);
        assert!(picks(&menu(&features, Some("com.apple.mail"), false)).contains(&run));
        assert!(!picks(&menu(&features, Some("com.apple.Notes"), false)).contains(&run));
        assert!(!picks(&menu(&features, None, false)).contains(&run));
    }

    #[test]
    fn only_enabled_actions_are_listed_and_hotkeys_show() {
        let mut features: Vec<_> = CATALOG.iter().map(|entry| on(entry.id, None)).collect();
        let first = CATALOG.iter().find(|entry| entry.kind == Kind::Action).unwrap().id;
        features[first as usize].enabled = false;
        features[FeatureId::DarkModeToggle as usize].hotkey = Some(hotkey::parse("cmd+alt+d").unwrap());
        let items = menu(&features, None, true);
        for pick in picks(&items) {
            if let Pick::Run(id) = pick {
                assert!(id != first && id.descriptor().kind == Kind::Action, "{id:?}");
            }
        }
        let shortcuts: Vec<_> =
            items.iter().filter_map(TrayItem::key_equivalent_shortcut).map(ToString::to_string).collect();
        assert_eq!(shortcuts, ["alt+super+d"]);
    }
}
