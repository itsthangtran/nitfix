//! Quit all apps, and reset an app's privacy permissions.

use crate::{
    common::{Options, app_id, app_list, background},
    desktop,
};
use anyhow::{Context, Result, bail};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output, settings::OptionSpec};
use nitfix_platform::{
    apps::{self, App},
    log,
    overlay::{self, Question},
    tcc,
};
use std::{path::Path, time::Duration};

pub struct QuitAll {
    pub keep_front: bool,
}

/// Quit all also closes Finder's windows, because Finder itself never quits.
fn to_quit(running: Vec<App>, excluded: &[String], front: Option<i32>) -> Vec<App> {
    let keeps_finder = front.is_some();
    running
        .into_iter()
        .filter(|app| app.regular && Some(app.pid) != front && !excluded.contains(&app.bundle))
        .filter(|app| !(keeps_finder && app.bundle == crate::common::FINDER))
        .collect()
}

impl Feature for QuitAll {
    fn id(&self) -> FeatureId {
        if self.keep_front { FeatureId::QuitAllExceptFront } else { FeatureId::QuitAllApps }
    }

    fn run(&mut self, _invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        let excluded = Options::load(host, self.id()).apps("excluded-apps");
        let front = if self.keep_front { Some(desktop::front_app()?.pid) } else { None };
        background(self.id(), move || {
            for app in to_quit(desktop::regular_apps(), &excluded, front) {
                if let Err(error) = desktop::quit(&app) {
                    log::info(format_args!("{} did not accept: {error:#}", app.name));
                }
            }
            Ok(())
        });
        Ok(Output::default())
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![app_list("excluded-apps", "Excluded apps")]
    }
}

pub struct ResetPermissions;

impl Feature for ResetPermissions {
    fn id(&self) -> FeatureId {
        FeatureId::ResetAppPermissions
    }

    /// `args.app` or a given path names the app and resets at once. Otherwise the person chooses
    /// and confirms.
    fn run(&mut self, invocation: &Invocation, _host: &dyn Host) -> Result<Output> {
        let named = match invocation.args.get("app") {
            Some(app) => Some(app_id(app).context("The app was not found")?),
            None => {
                invocation.paths.first().map(|path| apps::bundle_id(path).context("This is not an app")).transpose()?
            }
        };
        background(self.id(), move || match named {
            Some(bundle) => reset(&bundle),
            None => choose_and_reset(),
        });
        Ok(Output::default())
    }
}

fn choose_and_reset() -> Result<()> {
    let chosen = overlay::choose_files(
        "Choose an app to reset its privacy permissions.",
        "app",
        Some(Path::new("/Applications")),
        false,
    )?;
    let Some(path) = chosen.into_iter().next() else { return Ok(()) };
    let bundle = apps::bundle_id(&path).context("The app has no bundle identifier")?;
    let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let mut text = "The app has to ask again for access to your files, camera, microphone and everything else. Local Network access stays.".to_owned();
    if !apps::find(&bundle).is_empty() {
        text.push_str(" The app quits and opens again.");
    }
    let buttons = vec!["Reset".to_owned(), "Cancel".to_owned()];
    if overlay::ask(Question {
        title: format!("Reset the privacy permissions of {name}?"),
        text,
        buttons,
        icon: Some(path),
    })? == 0
    {
        let result = reset(&bundle);
        if let Err(error) = &result {
            overlay::tell(&format!("The permissions of {name} were not reset"), &format!("{error:#}"))?;
        }
        return result;
    }
    Ok(())
}

fn reset(bundle: &str) -> Result<()> {
    if !valid_id(bundle) {
        bail!("{bundle} is not a bundle identifier");
    }
    let own = std::process::id() as i32;
    let running = apps::find(bundle).into_iter().find(|app| app.pid != own);
    if let Some(app) = &running {
        desktop::quit_and_wait(app, Duration::from_secs(20))?;
    }
    let result = tcc::reset(bundle);
    if running.is_some() {
        apps::launch(bundle, false)?;
    }
    result
}

/// Keeps option-like and path-like text away from command line tools.
pub fn valid_id(bundle: &str) -> bool {
    bundle.starts_with(|first: char| first.is_ascii_alphanumeric())
        && bundle.chars().all(|other| other.is_ascii_alphanumeric() || matches!(other, '.' | '-' | '_'))
        && !["NSGlobalDomain", "kCFPreferencesAnyApplication"].contains(&bundle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::FINDER;

    fn app(pid: i32, bundle: &str, regular: bool) -> App {
        App { pid, bundle: bundle.into(), name: bundle.into(), path: None, active: false, hidden: false, regular }
    }

    #[test]
    fn menu_bar_front_and_excluded_apps_stay() {
        let running = || vec![app(1, FINDER, true), app(2, "notes", true), app(3, "mail", true), app(4, "menu", false)];
        let pids = |excluded: &[&str], front| {
            let excluded: Vec<String> = excluded.iter().map(|app| (*app).into()).collect();
            to_quit(running(), &excluded, front).iter().map(|app| app.pid).collect::<Vec<_>>()
        };
        assert_eq!(pids(&[], None), [1, 2, 3]);
        assert_eq!(pids(&["mail"], None), [1, 2]);
        assert_eq!(pids(&[], Some(2)), [3]);
    }

    #[test]
    fn bundle_ids_cannot_be_options_or_paths() {
        assert!(valid_id("com.apple.TextEdit") && valid_id("9.app_x-y"));
        assert!(!["", "-g", "/tmp/x", "a b", "NSGlobalDomain", "../x"].iter().any(|id| valid_id(id)));
    }
}
