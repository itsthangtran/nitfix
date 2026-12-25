//! Runs favorite shortcuts from the menu.

use crate::util;
use anyhow::{Result, bail};
use nitfix_core::{
    Feature, FeatureId, Host, Invocation, Output,
    settings::{Control, OptionSpec},
};
use nitfix_platform::{apps, shortcuts_app};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct RunShortcuts {
    /// Every shortcut on the Mac, as of the last look.
    installed: Arc<Mutex<Vec<String>>>,
}

/// The favorites to show while `front` is active. An empty app list means always.
fn visible(options: &Value, front: Option<&str>) -> Vec<String> {
    let apps = util::list(options, "apps");
    let shown = apps.is_empty() || front.is_some_and(|front| apps.iter().any(|app| app == front));
    if shown { util::list(options, "shortcuts") } else { Vec::new() }
}

impl RunShortcuts {
    fn refresh(&self) -> Result<()> {
        let installed = self.installed.clone();
        util::background("shortcuts-list", move || {
            let names = shortcuts_app::list()?;
            if let Ok(mut installed) = installed.lock() {
                *installed = names;
            }
            Ok(())
        })
    }
}

impl Feature for RunShortcuts {
    fn id(&self) -> FeatureId {
        FeatureId::RunShortcutsMenu
    }

    /// `{"name": "…"}` runs a shortcut. `{"list": "menu"}` answers a JSON array of the favorites to
    /// show now, and `{"list": "all"}` every shortcut as of the last call, which also looks again.
    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        let args = &invocation.args;
        let front =
            || args.get("front").and_then(Value::as_str).map(str::to_owned).or_else(|| Some(apps::frontmost()?.bundle));
        match args.get("list").and_then(Value::as_str) {
            Some("all") => {
                self.refresh()?;
                let names = self.installed.lock().map(|names| names.clone()).unwrap_or_default();
                return Ok(util::say(json!(names).to_string()));
            }
            Some("menu") => {
                return Ok(util::say(json!(visible(&host.options(self.id()), front().as_deref())).to_string()));
            }
            Some(_) => bail!("The list must be menu or all"),
            None => {}
        }
        let name = match args.get("name").and_then(Value::as_str) {
            Some(name) => name.to_owned(),
            None => match visible(&host.options(self.id()), front().as_deref()).as_slice() {
                [only] => only.clone(),
                [] => bail!("Add a favorite shortcut in Settings first"),
                _ => bail!("Choose one of the favorite shortcuts in the menu"),
            },
        };
        util::background("shortcut", move || shortcuts_app::run(&name))?;
        Ok(Output::default())
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        let shortcuts = Control::Text { default: String::new() };
        vec![
            OptionSpec {
                key: "shortcuts".into(),
                label: "Favorite shortcuts, separated by commas".into(),
                control: shortcuts,
            },
            util::switch("submenu", "Show them in a submenu", false),
            OptionSpec {
                key: "apps".into(),
                label: "Only while one of these apps is active".into(),
                control: Control::AppList,
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn favorites_can_depend_on_the_active_app() {
        let options = json!({"shortcuts": ["One", "Two"], "apps": ["com.apple.finder"]});
        assert_eq!(visible(&options, Some("com.apple.finder")), ["One", "Two"]);
        assert!(visible(&options, Some("com.apple.Safari")).is_empty());
        assert!(visible(&options, None).is_empty());
        assert_eq!(visible(&json!({"shortcuts": "One, Two"}), None), ["One", "Two"]);
    }
}
