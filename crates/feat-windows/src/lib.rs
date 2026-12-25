//! Windows, Dock and apps.

mod common;
mod desktop;
mod dock_clicks;
mod dock_map;
mod dock_prefs;
mod dock_swipe;
mod guards;
mod mission;
mod quit_last;
mod scroll_focus;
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
    ];
    features.extend(mission::features());
    features.extend(traffic::features());
    features.extend(guards::features());
    features.extend(window_actions::features());
    features.extend(dock_clicks::features());
    features
}
