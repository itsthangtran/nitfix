//! Opens panes deep inside System Settings.

use crate::support::{background, failure};
use anyhow::{Result, anyhow};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output, Permission, Signal};
use nitfix_platform::{
    apps,
    ax::Element,
    defaults::Domain,
    permissions, process,
    system_panes::{Control, find_control, has_sheet},
};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    thread::sleep,
    time::{Duration, Instant},
};

pub const SETTINGS: &str = "com.apple.systempreferences";
const PATIENCE: Duration = Duration::from_secs(8);
const PAUSE: Duration = Duration::from_millis(250);
const TOOL_TIMEOUT: Duration = Duration::from_secs(3);

const ICLOUD_TEXT: &str =
    "/System/Library/PrivateFrameworks/iCloudSettings.framework/Versions/A/Resources/Localizable-iCloud.loctable";
const DESKTOP_TEXT: &str =
    "/System/Library/ExtensionKit/Extensions/DesktopSettings.appex/Contents/Resources/Localizable.loctable";

const HIDE_MY_EMAIL: &str = "x-apple.systempreferences:com.apple.systempreferences.AppleIDSettings?email/prefs/storage?root=APPLE_ACCOUNT&path=ICLOUD_SERVICE/HIDE_MY_EMAIL";
const PRIVATE_RELAY: &str = "x-apple.systempreferences:com.apple.systempreferences.AppleIDSettings?email/prefs/accountDetails?path=InternetPrivacy";
const VPN: &str = "x-apple.systempreferences:com.apple.NetworkExtensionSettingsUI.NESettingsUIExtension";
const DESKTOP: &str = "x-apple.systempreferences:com.apple.Desktop-Settings.extension";

/// Table names to try for a language such as `zh-Hans-VN`.
fn tables(language: &str) -> Vec<String> {
    let joined = language.replace('-', "_");
    let base = language.split('-').next().unwrap_or(language).to_owned();
    let mut tables = vec![joined];
    if language.contains("Hans") {
        tables.push("zh_CN".into());
    } else if language.contains("Hant") {
        tables.push(if language.ends_with("HK") { "zh_HK" } else { "zh_TW" }.into());
    }
    if base == "es" {
        tables.push("es_419".into());
    }
    if base == "pt" {
        tables.push("pt_PT".into());
    }
    tables.push(base);
    tables
}

/// How System Settings may spell a label in the user's languages.
pub fn labels(file: &str, key: &str) -> Vec<String> {
    let languages = Domain::global().read("AppleLanguages").ok().flatten();
    let languages = languages.as_ref().and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
    let tables: BTreeSet<String> = languages.chain(["en"]).flat_map(tables).collect();
    let read = |table: &String| {
        let path = format!("{table}.{key}");
        let text = process::run("/usr/bin/plutil", &["-extract", &path, "raw", "-o", "-", file], TOOL_TIMEOUT).ok()?;
        Some(text.trim_end_matches('…').to_owned()).filter(|text| !text.is_empty())
    };
    tables.iter().filter_map(read).collect::<BTreeSet<_>>().into_iter().collect()
}

pub fn settings_pid() -> Option<i32> {
    apps::find(SETTINGS).first().map(|app| app.pid)
}

/// Repeats `step` until it returns something or time runs out.
pub fn poll<T>(mut step: impl FnMut() -> Result<Option<T>>) -> Result<Option<T>> {
    let deadline = Instant::now() + PATIENCE;
    loop {
        if let Some(found) = step()? {
            return Ok(Some(found));
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        sleep(PAUSE);
    }
}

/// Finds a control in System Settings. Trouble while the window loads counts as not found yet.
pub fn control(control: Control, titles: &[String]) -> Option<Element> {
    find_control(settings_pid()?, control, titles).ok().flatten()
}

/// Opens a link and presses the button that leads to the pane, in case the link stopped short
/// of it. Without the Accessibility permission the link alone has to do.
fn open(link: &str, table: &str, key: &str) -> Result<()> {
    apps::open_url(link)?;
    if !permissions::check(Permission::Accessibility) {
        return Ok(());
    }
    let titles = labels(table, key);
    let button = poll(|| {
        if settings_pid().is_some_and(has_sheet) {
            return Ok(Some(None));
        }
        Ok(control(Control::Button, &titles).map(Some))
    })?;
    if let Some(Some(button)) = button {
        // Give the link a moment to open the sheet itself.
        sleep(Duration::from_secs(1));
        if !settings_pid().is_some_and(has_sheet) {
            button.perform("AXPress").map_err(|error| anyhow!("{error}"))?;
        }
    }
    Ok(())
}

pub fn open_hot_corners() -> Result<()> {
    open(DESKTOP, DESKTOP_TEXT, "Hot Corners…")
}

struct Pane {
    id: FeatureId,
    open: fn() -> Result<()>,
}

impl Feature for Pane {
    fn id(&self) -> FeatureId {
        self.id
    }

    fn on_signal(&mut self, signal: &Signal, _host: &dyn Host) -> Result<()> {
        failure(signal)
    }

    fn run(&mut self, _invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        background(host, self.id, self.open)?;
        Ok(Output::default())
    }
}

pub fn features() -> Vec<Box<dyn Feature>> {
    vec![
        Box::new(Pane { id: FeatureId::OpenHideMyEmail, open: || open(HIDE_MY_EMAIL, ICLOUD_TEXT, "HIDE_MY_EMAIL") }),
        Box::new(Pane { id: FeatureId::OpenPrivateRelay, open: || open(PRIVATE_RELAY, ICLOUD_TEXT, "PRIVATE_RELAY") }),
        Box::new(Pane { id: FeatureId::OpenVpnFilters, open: || apps::open_url(VPN) }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_tables_follow_apple_names() {
        assert!(tables("zh-Hans-VN").contains(&"zh_CN".into()));
        assert!(tables("zh-Hant-HK").contains(&"zh_HK".into()));
        assert_eq!(tables("en-VN"), ["en_VN", "en"]);
    }

    #[test]
    fn system_settings_still_has_the_labels() {
        assert!(labels(ICLOUD_TEXT, "HIDE_MY_EMAIL").contains(&"Hide My Email".into()));
        assert!(labels(ICLOUD_TEXT, "PRIVATE_RELAY").contains(&"Private Relay".into()));
        assert!(labels(DESKTOP_TEXT, "Hot Corners…").contains(&"Hot Corners".into()));
    }
}
