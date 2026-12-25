//! Keyboard, pointer, utilities, menu bar and notifications.

mod awake;
mod browser;
mod combos;
mod elements;
mod hyper;
mod inspector;
mod keys;
mod lock;
mod menu_windows;
mod notifications;
mod pointer;
mod run_shortcuts;
mod spotlight;
mod steps;
mod touch;
mod util;

use menu_windows::MenuWindow;
use nitfix_core::Feature;
use notifications::Action;
use spotlight::Tab;
use steps::Level;

pub fn features() -> Vec<Box<dyn Feature>> {
    hyper::recover();
    build()
}

fn build() -> Vec<Box<dyn Feature>> {
    let [passwords, weather, now_playing] = MenuWindow::all();
    vec![
        Box::new(hyper::HyperKey::new()),
        Box::new(keys::ShortcutSounds),
        Box::new(keys::DisableCommandTab),
        Box::new(keys::CapsLockDelay),
        Box::new(steps::KeySteps::new(Level::Volume)),
        Box::new(steps::KeySteps::new(Level::Brightness)),
        Box::new(Tab::Apps),
        Box::new(Tab::Files),
        Box::new(Tab::Actions),
        Box::new(Tab::Clipboard),
        Box::new(keys::Backlight { up: true }),
        Box::new(keys::Backlight { up: false }),
        Box::new(inspector::Inspector::default()),
        Box::new(lock::LockMode::cleaning()),
        Box::new(lock::LockMode::cat()),
        Box::new(run_shortcuts::RunShortcuts::default()),
        Box::new(awake::KeepAwake::default()),
        Box::new(browser::DefaultBrowser),
        Box::new(touch::MiddleClick::default()),
        Box::new(touch::SlideLevel::new(Level::Volume)),
        Box::new(touch::SlideLevel::new(Level::Brightness)),
        Box::new(pointer::CenterOnWake),
        Box::new(pointer::HideIdle::new()),
        Box::new(pointer::CenterPointer),
        Box::new(pointer::TogglePointer),
        Box::new(passwords),
        Box::new(weather),
        Box::new(now_playing),
        Box::new(Action::ClearAll),
        Box::new(Action::ClearVisible),
        Box::new(Action::ClearTop),
        Box::new(Action::ClickTop),
        Box::new(notifications::AutomationNotices::default()),
    ]
}

#[cfg(test)]
mod tests {
    use nitfix_core::{CATALOG, Group};

    #[test]
    fn every_catalog_row_of_these_groups_has_one_feature() {
        let groups = [Group::Keyboard, Group::Pointer, Group::Utilities, Group::MenuBar, Group::Notifications];
        let mut wanted: Vec<_> = CATALOG.iter().filter(|row| groups.contains(&row.group)).map(|row| row.slug).collect();
        let mut built: Vec<_> = super::build().iter().map(|feature| feature.id().slug()).collect();
        wanted.sort_unstable();
        built.sort_unstable();
        assert_eq!(built, wanted);
    }
}
