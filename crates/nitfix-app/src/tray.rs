//! The menu bar menu, built from plain feature state.

use crate::hotkey;
use nitfix_core::{FeatureId, Group, ipc::FeatureState};
use rune::TrayItem;
use serde_json::Value;
use std::collections::HashSet;

/// Actions with two states that answer `{"state": "get"}`. Others may do their work when asked, so
/// only these are ever asked.
const ASKED: [FeatureId; 2] = [FeatureId::ToggleMicMute, FeatureId::DesktopIconsToggle];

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
            slug => FeatureId::from_slug(slug).map(Self::Run),
        }
    }
}

/// The features to ask for their state each time the menu opens.
pub fn questions(features: &[FeatureState]) -> impl Iterator<Item = FeatureId> {
    features.iter().filter(|state| state.enabled && ASKED.contains(&state.id)).map(|state| state.id)
}

/// Whether the Mac is kept awake now. A session with another process id is from before a crash.
fn awake(state: &FeatureState) -> bool {
    let pid = state.options.get("session").and_then(|session| session.get("pid")).and_then(Value::as_u64);
    pid == Some(u64::from(std::process::id()))
}

/// `on` holds the features that answered that they are on.
pub fn menu(features: &[FeatureState], on: &HashSet<FeatureId>, launch_at_login: bool) -> Vec<TrayItem> {
    let mut items = Vec::new();
    for group in [Group::MenuBar, Group::ScreenCapture] {
        let enabled = features.iter().filter(|state| state.enabled && state.id.descriptor().group == group);
        let before = items.len();
        items.extend(enabled.map(|state| item(state, on)));
        if items.len() > before {
            items.push(TrayItem::Separator);
        }
    }
    items.push(TrayItem::action("settings", "Settings…"));
    items.push(TrayItem::check("launch-at-login", "Launch at login", launch_at_login));
    items.push(TrayItem::Separator);
    items.push(TrayItem::action("quit", "Quit Nitfix"));
    items
}

fn item(state: &FeatureState, on: &HashSet<FeatureId>) -> TrayItem {
    let entry = state.id.descriptor();
    let item = match state.id {
        FeatureId::KeepAwake => TrayItem::check(entry.slug, entry.title, awake(state)),
        id if ASKED.contains(&id) => TrayItem::check(entry.slug, entry.title, on.contains(&id)),
        _ => TrayItem::action(entry.slug, entry.title),
    };
    match state.hotkey.and_then(hotkey::to_shortcut) {
        Some(shortcut) => item.key_equivalent(shortcut),
        None => item,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nitfix_core::CATALOG;
    use serde_json::json;

    fn features(enabled: bool) -> Vec<FeatureState> {
        let state = |entry: &nitfix_core::Descriptor| FeatureState {
            id: entry.id,
            enabled,
            hotkey: None,
            options: Value::Null,
            specs: Vec::new(),
            problem: None,
        };
        CATALOG.iter().map(state).collect()
    }

    /// Each row as its id, with a mark when checked.
    fn shape(items: &[TrayItem]) -> Vec<String> {
        let row = |item: &TrayItem| match item {
            TrayItem::Action { id, .. } => id.clone(),
            TrayItem::Check { id, checked, .. } => format!("{id}{}", if *checked { " ✓" } else { "" }),
            TrayItem::Separator => "-".into(),
            other => panic!("unexpected {other:?}"),
        };
        items.iter().map(row).collect()
    }

    #[test]
    fn menu_bar_actions_come_first_then_screen_actions_then_the_app() {
        assert_eq!(
            shape(&menu(&features(true), &HashSet::new(), true)),
            [
                "keep-awake",
                "toggle-mic-mute",
                "cycle-audio-output",
                "clear-all-notifications",
                "eject-all-disks",
                "desktop-icons-toggle",
                "-",
                "capture-text",
                "scan-code-screen",
                "pick-color",
                "-",
                "settings",
                "launch-at-login ✓",
                "-",
                "quit"
            ]
        );
    }

    #[test]
    fn features_that_are_off_are_neither_listed_nor_asked() {
        let features = features(false);
        assert_eq!(shape(&menu(&features, &HashSet::new(), false)), ["settings", "launch-at-login", "-", "quit"]);
        assert_eq!(questions(&features).count(), 0);
    }

    #[test]
    fn a_shortcut_shows_next_to_its_action() {
        let mut features = features(true);
        features[FeatureId::PickColor as usize].hotkey = Some(hotkey::parse("cmd+alt+d").unwrap());
        let items = menu(&features, &HashSet::new(), false);
        let shortcuts: Vec<_> =
            items.iter().filter_map(TrayItem::key_equivalent_shortcut).map(ToString::to_string).collect();
        assert_eq!(shortcuts, ["alt+super+d"]);
    }

    #[test]
    fn checkmarks_follow_the_answers() {
        let features = features(true);
        assert_eq!(questions(&features).collect::<Vec<_>>(), ASKED);
        let shown = shape(&menu(&features, &HashSet::from([FeatureId::ToggleMicMute]), false));
        assert!(shown.contains(&"toggle-mic-mute ✓".into()) && shown.contains(&"desktop-icons-toggle".into()));
    }

    #[test]
    fn a_session_from_before_a_crash_does_not_count_as_awake() {
        for (pid, shown) in [(std::process::id(), "keep-awake ✓"), (1, "keep-awake")] {
            let mut features = features(true);
            features[FeatureId::KeepAwake as usize].options = json!({"session": {"pid": pid}});
            assert_eq!(shape(&menu(&features, &HashSet::new(), false))[0], shown);
        }
    }
}
