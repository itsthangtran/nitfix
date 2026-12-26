//! The files on the desktop.

use anyhow::Result;
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output};
use nitfix_platform::defaults::{self, Domain};
use serde_json::{Value, json};

/// Finder draws no desktop at all without it. Many people turn it off by hand to hide their icons.
const FINDER_DESKTOP: &str = "CreateDesktop";

/// A preference as true or false. `defaults write` without a type stores text.
fn flag(value: Option<Value>, unset: bool) -> bool {
    match value {
        Some(Value::Bool(on)) => on,
        Some(Value::Number(number)) => number.as_f64() != Some(0.0),
        Some(Value::String(word)) => !matches!(word.to_ascii_lowercase().as_str(), "" | "0" | "false" | "no"),
        _ => unset,
    }
}

struct Desktop {
    manager: Domain,
    finder: Domain,
}

impl Desktop {
    /// The setting that hides the icons, and its value. Stage Manager has its own, which hides them unless told otherwise.
    fn hidden(&self) -> Result<(&'static str, bool)> {
        let stage_manager = flag(self.manager.read("GloballyEnabled")?, false);
        let key = if stage_manager { "HideDesktop" } else { "StandardHideDesktopIcons" };
        Ok((key, flag(self.manager.read(key)?, stage_manager)))
    }

    fn is_visible(&self) -> Result<bool> {
        Ok(!self.hidden()?.1 && flag(self.finder.read(FINDER_DESKTOP)?, true))
    }

    /// Returns whether Finder has to restart.
    fn show(&self, visible: bool) -> Result<bool> {
        let (key, hidden) = self.hidden()?;
        if hidden == visible {
            self.manager.write(key, Some(&json!(!visible)))?;
        }
        if visible && !flag(self.finder.read(FINDER_DESKTOP)?, true) {
            return self.finder.write(FINDER_DESKTOP, Some(&json!(true)));
        }
        Ok(false)
    }
}

pub struct DesktopIcons;

impl Feature for DesktopIcons {
    fn id(&self) -> FeatureId {
        FeatureId::DesktopIconsToggle
    }

    /// The menu asks with `{"state": "get"}` whether the icons show.
    fn run(&mut self, invocation: &Invocation, _: &dyn Host) -> Result<Output> {
        let desktop =
            Desktop { manager: Domain::app("com.apple.WindowManager"), finder: Domain::app("com.apple.finder") };
        let mut visible = desktop.is_visible()?;
        if invocation.args["state"] != "get" {
            visible = !visible;
            if desktop.show(visible)? {
                defaults::restart("Finder");
            }
        }
        Ok(Output { text: Some(if visible { "on" } else { "off" }.into()), ..Output::default() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn with_desktop(name: &str, test: impl FnOnce(&Desktop) -> Result<()>) -> Result<()> {
        let folder = std::env::temp_dir().canonicalize()?.join(format!("nitfix-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder)?;
        let domain = |name: &str| Domain::app(folder.join(name).to_string_lossy());
        test(&Desktop { manager: domain("manager"), finder: domain("finder") })?;
        fs::remove_dir_all(&folder)?;
        Ok(())
    }

    #[test]
    fn icons_hide_and_come_back_without_a_finder_restart() -> Result<()> {
        with_desktop("icons", |desktop| {
            assert!(desktop.is_visible()?);
            assert!(!desktop.show(false)?);
            assert!(!desktop.is_visible()?);
            assert!(!desktop.show(true)?);
            assert!(desktop.is_visible()?);
            Ok(())
        })
    }

    #[test]
    fn icons_hidden_by_hand_come_back_too() -> Result<()> {
        with_desktop("no-desktop", |desktop| {
            desktop.finder.write(FINDER_DESKTOP, Some(&json!("NO")))?;
            assert!(!desktop.is_visible()?);
            assert!(desktop.show(true)?);
            assert!(desktop.is_visible()?);
            Ok(())
        })
    }

    #[test]
    fn stage_manager_keeps_its_own_setting() -> Result<()> {
        with_desktop("stage-manager", |desktop| {
            desktop.manager.write("GloballyEnabled", Some(&json!(true)))?;
            assert!(!desktop.is_visible()?);
            desktop.show(true)?;
            assert!(desktop.is_visible()?);
            assert_eq!(desktop.manager.read("StandardHideDesktopIcons")?, None);
            Ok(())
        })
    }

    #[test]
    fn flags_accept_what_defaults_write_stores() {
        for off in [json!(false), json!(0), json!("false"), json!("NO")] {
            assert!(!flag(Some(off.clone()), true), "{off}");
        }
        assert!(flag(Some(json!("1")), false) && flag(None, true) && !flag(None, false));
    }
}
