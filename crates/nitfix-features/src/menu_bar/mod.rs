//! The menu bar actions that change macOS itself.

mod awake;
mod desktop;
mod notifications;

use nitfix_core::Feature;

pub fn features() -> Vec<Box<dyn Feature>> {
    vec![
        Box::new(awake::KeepAwake::default()),
        Box::new(notifications::ClearNotifications),
        Box::new(desktop::DesktopIcons),
    ]
}
