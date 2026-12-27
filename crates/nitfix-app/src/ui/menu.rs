//! The actions in the menu bar menu. Swift adds the rows of the app itself.

use super::{model::Shortcut, names};
use nitfix_core::{FeatureId, Group, ipc::FeatureState};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;

/// Actions with two states that answer `{"state": "get"}`. Others may do their work when asked, so
/// only these are ever asked.
const ASKED: [FeatureId; 2] = [FeatureId::ToggleMicMute, FeatureId::DesktopIconsToggle];

#[derive(Debug, PartialEq, Serialize)]
pub struct MenuRow {
    pub id: &'static str,
    pub title: &'static str,
    pub checked: bool,
    pub shortcut: Option<Shortcut>,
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

/// Groups of rows. `on` holds the features that answered that they are on.
pub fn menu(features: &[FeatureState], on: &HashSet<FeatureId>) -> Vec<Vec<MenuRow>> {
    let rows = |group: Group| {
        let enabled = features.iter().filter(move |state| state.enabled && state.id.descriptor().group == group);
        enabled.map(|state| row(state, on)).collect::<Vec<_>>()
    };
    names::ACTIONS.into_iter().map(rows).filter(|rows| !rows.is_empty()).collect()
}

fn row(state: &FeatureState, on: &HashSet<FeatureId>) -> MenuRow {
    let entry = state.id.descriptor();
    MenuRow {
        id: entry.slug,
        title: entry.title,
        checked: if state.id == FeatureId::KeepAwake { awake(state) } else { on.contains(&state.id) },
        shortcut: state.hotkey.and_then(Shortcut::new),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::state::tests::features;
    use serde_json::json;

    /// Each row as its id, with a mark when checked.
    fn shape(features: &[FeatureState], on: &[FeatureId]) -> Vec<Vec<String>> {
        let row = |row: &MenuRow| format!("{}{}", row.id, if row.checked { " ✓" } else { "" });
        menu(features, &on.iter().copied().collect()).iter().map(|rows| rows.iter().map(row).collect()).collect()
    }

    #[test]
    fn menu_bar_actions_come_first_then_screen_actions() {
        assert_eq!(
            shape(&features(true), &[FeatureId::ToggleMicMute]),
            [
                vec![
                    "keep-awake",
                    "toggle-mic-mute ✓",
                    "cycle-audio-output",
                    "clear-all-notifications",
                    "eject-all-disks",
                    "desktop-icons-toggle",
                    "cleaning-mode",
                    "cat-mode",
                ],
                vec!["capture-text", "scan-code-screen", "pick-color"],
            ]
        );
    }

    #[test]
    fn features_that_are_off_are_neither_listed_nor_asked() {
        assert!(menu(&features(false), &HashSet::new()).is_empty());
        assert_eq!(questions(&features(false)).count(), 0);
        assert_eq!(questions(&features(true)).collect::<Vec<_>>(), ASKED);
    }

    #[test]
    fn a_session_from_before_a_crash_does_not_count_as_awake() {
        for (pid, shown) in [(std::process::id(), "keep-awake ✓"), (1, "keep-awake")] {
            let mut features = features(true);
            features[FeatureId::KeepAwake as usize].options = json!({"session": {"pid": pid}});
            assert_eq!(shape(&features, &[])[0][0], shown);
        }
    }
}
