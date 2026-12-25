//! Changes the default browser and answers the system's question about it.

use crate::{elements, util};
use anyhow::{Result, bail};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output, Permission, settings::OptionSpec};
use nitfix_platform::{
    apps,
    ax::Element,
    browser::{self, Browser},
    defaults, permissions,
};
use serde_json::{Value, json};
use std::{path::Path, time::Duration};

pub const CHANGED: &str = "io.github.itsthangtran.nitfix.defaultBrowserDidChange";
const DIALOG_HOST: &str = "com.apple.coreservices.uiagent";
/// The first button switches and the second keeps the current browser.
const SWITCH: &str = "action-button-1";
const KEEP: &str = "action-button-2";

pub struct DefaultBrowser;

fn current() -> String {
    apps::default_for_scheme("https").unwrap_or_default()
}

/// The same process also shows warnings about downloaded apps, so the button must name the new
/// browser and sit next to a second choice.
fn is_question(switch_title: &str, has_keep: bool, target: &Browser) -> bool {
    let stem = Path::new(&target.path).file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    has_keep
        && [&target.name, &target.bundle, &stem]
            .iter()
            .any(|name| !name.is_empty() && switch_title.contains(name.as_str()))
}

fn switch_button(target: &Browser) -> Option<Element> {
    let (_, app) = elements::app(DIALOG_HOST)?;
    app.windows().ok()?.iter().find_map(|window| {
        let button =
            |id: &'static str| elements::search(window, 2, &move |element| elements::has(element, "AXIdentifier", id));
        let switch = button(SWITCH)?;
        let title = switch.string("AXTitle").ok()?;
        is_question(&title, button(KEEP).is_some(), target).then_some(switch)
    })
}

fn change(target: Browser) -> Result<()> {
    let bundle = target.bundle.clone();
    // This one call moves http, https and web pages, and returns after the answer.
    util::background("default-browser-request", move || apps::set_default_for_scheme("http", &bundle))?;
    let is_done = || (current() == target.bundle).then_some(());
    if permissions::check(Permission::Accessibility) {
        let changed = elements::wait(Duration::from_secs(10), || {
            if let Some(button) = switch_button(&target)
                && elements::press(&button).is_ok()
            {
                return elements::wait(Duration::from_secs(2), is_done);
            }
            is_done()
        });
        if changed.is_none() {
            bail!("The default browser did not change to {}", target.name);
        }
    } else if elements::wait(Duration::from_secs(120), is_done).is_none() {
        // Without the permission the user answers the question.
        return Ok(());
    }
    defaults::notify(CHANGED);
    Ok(())
}

impl Feature for DefaultBrowser {
    fn id(&self) -> FeatureId {
        FeatureId::DefaultBrowser
    }

    /// `{"bundle": "…"}` makes a browser the default, and with `"open": true` opens it instead.
    /// `{"list": true}` answers a JSON array of the browsers. Otherwise answers the current one.
    fn run(&mut self, invocation: &Invocation, _: &dyn Host) -> Result<Output> {
        let args = &invocation.args;
        let now = current();
        if util::flag(args, "list", false) {
            let row = |found: Browser| json!({"current": found.bundle == now, "bundle": found.bundle, "name": found.name, "path": found.path});
            return Ok(util::say(Value::from_iter(browser::all().into_iter().map(row)).to_string()));
        }
        let Some(bundle) = args.get("bundle").and_then(Value::as_str).or(invocation.text.as_deref()) else {
            return Ok(util::say(now));
        };
        if util::flag(args, "open", false) {
            let bundle = bundle.to_owned();
            util::background("open-browser", move || apps::launch(&bundle, true))?;
            return Ok(Output::default());
        }
        let Some(target) = browser::all().into_iter().find(|found| found.bundle.eq_ignore_ascii_case(bundle)) else {
            bail!("{bundle} is not an installed browser");
        };
        let answer = util::say(target.bundle.clone());
        if target.bundle != now {
            util::background("default-browser", move || change(target))?;
        }
        Ok(answer)
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![util::switch("show-browsers", "List browsers in the menu", false)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_question_about_this_browser_is_answered() {
        let target = Browser {
            bundle: "org.mozilla.firefox".into(),
            name: "Firefox".into(),
            path: "/Applications/Firefox.app".into(),
        };
        assert!(is_question("Use “Firefox”", true, &target));
        assert!(is_question("„Firefox“ verwenden", true, &target));
        assert!(!is_question("Use “Safari”", true, &target));
        assert!(!is_question("Open", true, &target));
        assert!(!is_question("Use “Firefox”", false, &target));
    }
}
