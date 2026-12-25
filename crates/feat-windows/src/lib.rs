//! Windows, Dock and apps.

mod app_settings;
mod app_toggle;
mod auto_quit;
mod common;
mod desktop;
mod dmg;
mod dock_clicks;
mod dock_map;
mod dock_prefs;
mod dock_swipe;
mod guards;
mod mission;
mod quit_apps;
mod quit_last;
mod scroll_focus;
mod tickets;
mod traffic;
mod unminimize;
mod window_actions;
mod window_map;

use nitfix_core::Feature;

pub fn features() -> Vec<Box<dyn Feature>> {
    let mut features: Vec<Box<dyn Feature>> = vec![
        Box::new(scroll_focus::FocusOnScroll::default()),
        Box::new(unminimize::UnminimizeOnActivate::default()),
        Box::new(quit_last::QuitOnLastWindow::default()),
        Box::new(dock_swipe::DockSwipe::default()),
        Box::new(dock_prefs::EdgeBlock),
        Box::new(dock_prefs::NoDelay),
        Box::new(dock_prefs::Spacers),
        Box::new(auto_quit::AutoQuit::default()),
        Box::new(app_toggle::AppHotkeys::default()),
        Box::new(app_toggle::ToggleTerminal::default()),
        Box::new(app_settings::Export),
        Box::new(app_settings::Import),
        Box::new(dmg::InstallOffer),
        Box::new(dmg::AcceptLicense::default()),
        Box::new(quit_apps::QuitAll { keep_front: false }),
        Box::new(quit_apps::QuitAll { keep_front: true }),
        Box::new(quit_apps::ResetPermissions),
    ];
    features.extend(mission::features());
    features.extend(traffic::features());
    features.extend(guards::features());
    features.extend(window_actions::features());
    features.extend(dock_clicks::features());
    features
}

#[cfg(test)]
mod tests {
    use nitfix_core::{CATALOG, Group};
    use std::collections::BTreeSet;

    #[test]
    fn every_window_dock_and_app_entry_exists_once_with_unique_option_keys() {
        let features = super::features();
        let ids: BTreeSet<&str> = features.iter().map(|feature| feature.id().slug()).collect();
        assert_eq!(ids.len(), features.len());
        let wanted: BTreeSet<&str> = CATALOG
            .iter()
            .filter(|row| matches!(row.group, Group::Windows | Group::Dock | Group::Apps))
            .map(|row| row.id.slug())
            .collect();
        assert_eq!(ids, wanted);
        for feature in &features {
            let specs = feature.option_specs();
            let keys: BTreeSet<&str> = specs.iter().map(|spec| spec.key.as_str()).collect();
            assert_eq!(keys.len(), specs.len(), "{}", feature.id().slug());
        }
    }
}
