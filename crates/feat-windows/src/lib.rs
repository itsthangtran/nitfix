//! What Command+Q, the Dock and the window buttons do.

mod command_q;
mod common;
mod dock_click;
mod dock_map;
mod green_button;
mod quit_last;
mod unminimize;
mod window_map;

use nitfix_core::Feature;

pub fn features() -> Vec<Box<dyn Feature>> {
    vec![
        Box::new(command_q::GuardCommandQ::default()),
        Box::new(dock_click::DockClick::default()),
        Box::new(unminimize::UnminimizeOnActivate::default()),
        Box::new(quit_last::QuitOnLastWindow::default()),
        Box::new(green_button::GreenButtonFill::default()),
    ]
}
