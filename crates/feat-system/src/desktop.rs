//! Desktop icons and widgets. "On" means visible.

use crate::support::{flag, toggle};
use anyhow::Result;
use nitfix_core::{
    Feature, FeatureId, Host, Invocation, Output,
    settings::{Control, OptionSpec},
};
use nitfix_platform::defaults::{self, Domain};
use serde_json::json;

const WINDOW_MANAGER: &str = "com.apple.WindowManager";
const FINDER: &str = "com.apple.finder";

/// What macOS has saved. Stage Manager has its own pair of settings.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Desktop {
    stage_manager: bool,
    icons_hidden: bool,
    widgets_hidden: bool,
    /// Finder draws no desktop at all.
    no_desktop: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Change {
    icons_hidden: Option<bool>,
    widgets_hidden: Option<bool>,
    no_desktop: Option<bool>,
}

impl Desktop {
    fn icons_visible(self) -> bool {
        !self.icons_hidden && !self.no_desktop
    }

    fn show_icons(self, visible: bool, permanent: bool) -> Change {
        if visible {
            Change {
                icons_hidden: self.icons_hidden.then_some(false),
                no_desktop: self.no_desktop.then_some(false),
                ..Change::default()
            }
        } else if permanent {
            Change { no_desktop: (!self.no_desktop).then_some(true), ..Change::default() }
        } else {
            Change { icons_hidden: (!self.icons_hidden).then_some(true), ..Change::default() }
        }
    }

    fn show_widgets(self, visible: bool) -> Change {
        Change { widgets_hidden: (self.widgets_hidden == visible).then_some(!visible), ..Change::default() }
    }

    fn keys(self) -> (&'static str, &'static str) {
        if self.stage_manager {
            ("HideDesktop", "StageManagerHideWidgets")
        } else {
            ("StandardHideDesktopIcons", "StandardHideWidgets")
        }
    }

    fn read() -> Result<Self> {
        let manager = Domain::app(WINDOW_MANAGER);
        let mut desktop =
            Self { stage_manager: flag(manager.read("GloballyEnabled")?.as_ref(), false), ..Self::default() };
        let (icons, widgets) = desktop.keys();
        // Stage Manager hides the icons unless told otherwise.
        desktop.icons_hidden = flag(manager.read(icons)?.as_ref(), desktop.stage_manager);
        desktop.widgets_hidden = flag(manager.read(widgets)?.as_ref(), false);
        desktop.no_desktop = !flag(Domain::app(FINDER).read("CreateDesktop")?.as_ref(), true);
        Ok(desktop)
    }

    fn apply(self, change: Change) -> Result<()> {
        let manager = Domain::app(WINDOW_MANAGER);
        let (icons, widgets) = self.keys();
        if let Some(hidden) = change.icons_hidden {
            manager.write(icons, Some(&json!(hidden)))?;
        }
        if let Some(hidden) = change.widgets_hidden {
            manager.write(widgets, Some(&json!(hidden)))?;
        }
        if let Some(gone) = change.no_desktop {
            Domain::app(FINDER).write("CreateDesktop", Some(&json!(!gone)))?;
            defaults::restart("Finder");
        }
        Ok(())
    }
}

struct Icons;
struct Widgets;
struct Both;

fn permanent(host: &dyn Host) -> bool {
    flag(host.options(FeatureId::DesktopIconsToggle).get("hide-permanently"), false)
}

impl Feature for Icons {
    fn id(&self) -> FeatureId {
        FeatureId::DesktopIconsToggle
    }

    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        let desktop = Desktop::read()?;
        toggle(invocation, desktop.icons_visible(), |on| desktop.apply(desktop.show_icons(on, permanent(host))))
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![OptionSpec {
            key: "hide-permanently".into(),
            label: "Hide permanently, also in Mission Control (restarts Finder)".into(),
            control: Control::Switch { default: false },
        }]
    }
}

impl Feature for Widgets {
    fn id(&self) -> FeatureId {
        FeatureId::DesktopWidgetsToggle
    }

    fn run(&mut self, invocation: &Invocation, _host: &dyn Host) -> Result<Output> {
        let desktop = Desktop::read()?;
        toggle(invocation, !desktop.widgets_hidden, |on| desktop.apply(desktop.show_widgets(on)))
    }
}

impl Feature for Both {
    fn id(&self) -> FeatureId {
        FeatureId::DesktopIconsWidgetsToggle
    }

    /// Counts as on while either is visible, so the first run always clears the desktop.
    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        let desktop = Desktop::read()?;
        let icons = desktop.icons_visible();
        let widgets = !desktop.widgets_hidden;
        let asked = crate::support::Want::from(invocation)?;
        // "On" asks for both even when one is visible already.
        let now = if asked == crate::support::Want::Set(true) { icons && widgets } else { icons || widgets };
        toggle(invocation, now, |on| {
            let change = desktop.show_icons(on, permanent(host));
            desktop.apply(Change { widgets_hidden: desktop.show_widgets(on).widgets_hidden, ..change })
        })
    }
}

pub fn features() -> Vec<Box<dyn Feature>> {
    vec![Box::new(Icons), Box::new(Widgets), Box::new(Both)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(desktop: Desktop, change: Change) -> Desktop {
        Desktop {
            icons_hidden: change.icons_hidden.unwrap_or(desktop.icons_hidden),
            widgets_hidden: change.widgets_hidden.unwrap_or(desktop.widgets_hidden),
            no_desktop: change.no_desktop.unwrap_or(desktop.no_desktop),
            ..desktop
        }
    }

    #[test]
    fn showing_undoes_either_way_of_hiding() {
        for permanent in [false, true] {
            let hidden = after(Desktop::default(), Desktop::default().show_icons(false, permanent));
            assert!(!hidden.icons_visible());
            // The option may have changed in between.
            for later in [false, true] {
                assert!(after(hidden, hidden.show_icons(true, later)).icons_visible());
            }
        }
    }

    #[test]
    fn finder_restarts_only_for_the_permanent_way() {
        let shown = Desktop::default();
        assert_eq!(shown.show_icons(false, false).no_desktop, None);
        assert_eq!(shown.show_icons(false, true).no_desktop, Some(true));
        assert_eq!(shown.show_icons(true, true), Change::default());
    }

    #[test]
    fn stage_manager_settings_stay_apart() {
        let desktop = Desktop { stage_manager: true, ..Desktop::default() };
        assert_ne!(desktop.keys(), Desktop::default().keys());
        assert_eq!(desktop.show_widgets(false).widgets_hidden, Some(true));
        assert_eq!(desktop.show_widgets(true), Change::default());
    }
}
