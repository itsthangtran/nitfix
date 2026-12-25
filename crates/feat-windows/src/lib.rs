//! Windows, Dock and apps.

mod common;
mod desktop;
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
    ];
    features.extend(mission::features());
    features.extend(traffic::features());
    features.extend(guards::features());
    features.extend(window_actions::features());
    features
}
