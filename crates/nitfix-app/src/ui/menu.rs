//! The actions in the menu bar menu. Swift adds the rows of the app itself.

use super::{model::Shortcut, names};
use nitfix_core::{FeatureId, Group, Kind, ipc::FeatureState};
use serde::Serialize;
use std::collections::HashSet;

#[derive(Debug, PartialEq, Serialize)]
pub struct MenuRow {
    pub id: &'static str,
    pub title: &'static str,
    pub checked: bool,
    pub shortcut: Option<Shortcut>,
}

/// The features to ask for their state each time the menu opens.
pub fn questions(features: &[FeatureState]) -> impl Iterator<Item = FeatureId> {
    let shown = features.iter().filter(|state| state.enabled && state.id.descriptor().kind == Kind::Action);
    shown.map(|state| state.id)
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
        checked: on.contains(&state.id),
        shortcut: state.hotkey.and_then(Shortcut::new),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::state::tests::features;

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
    fn exactly_the_features_in_the_menu_are_asked() {
        assert!(menu(&features(false), &HashSet::new()).is_empty());
        assert_eq!(questions(&features(false)).count(), 0);
        let features = features(true);
        let mut listed: Vec<_> = menu(&features, &HashSet::new()).iter().flatten().map(|row| row.id).collect();
        let mut asked: Vec<_> = questions(&features).map(FeatureId::slug).collect();
        listed.sort_unstable();
        asked.sort_unstable();
        assert_eq!(asked, listed);
    }
}
