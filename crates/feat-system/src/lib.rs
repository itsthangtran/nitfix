//! Toggles, Apple apps, system and Shortcuts actions.

mod accent;
mod admin;
mod answers;
mod app_prefs;
mod desktop;
mod hot_corners;
mod iphone;
mod links;
mod panes;
mod recents;
mod state;
mod support;
mod system;
mod text_drag;
mod toggles;

use nitfix_core::Feature;

pub fn features() -> Vec<Box<dyn Feature>> {
    let mut features = toggles::features();
    features.extend(desktop::features());
    features.extend(links::features());
    features.extend(app_prefs::features());
    features.extend(panes::features());
    features.extend(admin::features());
    features.extend(system::features());
    features.push(Box::new(hot_corners::HotCorners));
    features.push(Box::new(iphone::IphoneNotifications::default()));
    features.push(Box::new(accent::HiddenAccent::default()));
    features.push(Box::new(recents::ClearRecents));
    features
}

#[cfg(test)]
mod tests {
    use nitfix_core::{CATALOG, Group, Kind};
    use std::collections::BTreeSet;

    #[test]
    fn every_catalog_row_has_exactly_one_feature() {
        let wanted: BTreeSet<_> = CATALOG
            .iter()
            .filter(|row| {
                matches!(row.group, Group::Toggles | Group::AppleApps | Group::System) && row.kind != Kind::Intent
            })
            .map(|row| row.id)
            .collect();
        let features = super::features();
        assert_eq!(features.iter().map(|feature| feature.id()).collect::<BTreeSet<_>>(), wanted);
        assert_eq!(features.len(), wanted.len());
    }
}
