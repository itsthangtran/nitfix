//! The menu bar menu, built from plain feature state.

use crate::{hotkey, ui::names};
use nitfix_core::{FeatureId, Kind, ipc::FeatureState};
use rune::TrayItem;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;

/// Actions that only make sense on what this app shows, with its bundle id.
const CONTEXTUAL: &[(FeatureId, &str)] =
    &[(FeatureId::MailCopyLink, "com.apple.mail"), (FeatureId::NotesCopyLink, "com.apple.Notes")];

/// Actions with two states that answer `{"state": "get"}`. Others may do their work when asked, so
/// only these are ever asked.
const CHECKED: [FeatureId; 14] = [
    FeatureId::DarkModeToggle,
    FeatureId::NightShiftToggle,
    FeatureId::TrueToneToggle,
    FeatureId::GrayscaleToggle,
    FeatureId::MenuBarAutohideToggle,
    FeatureId::FunctionKeysToggle,
    FeatureId::LowPowerToggle,
    FeatureId::DesktopIconsToggle,
    FeatureId::DesktopWidgetsToggle,
    FeatureId::DesktopIconsWidgetsToggle,
    FeatureId::HotCornersToggle,
    FeatureId::IosNotificationsToggle,
    FeatureId::ToggleMicMute,
    FeatureId::ToggleSoundMute,
];

#[derive(Debug, PartialEq)]
pub enum Pick {
    Run(FeatureId),
    /// Runs a favorite shortcut by name.
    Shortcut(String),
    /// Makes the browser with this bundle id the default, or opens it with Option held.
    Browser(String),
    /// Opens the window at a feature's options.
    Options(FeatureId),
    Settings,
    LaunchAtLogin,
    Quit,
}

impl Pick {
    pub fn from_id(id: &str) -> Option<Self> {
        match id.split_once(':') {
            Some(("run", slug)) => FeatureId::from_slug(slug).map(Self::Run),
            Some(("options", slug)) => FeatureId::from_slug(slug).map(Self::Options),
            Some(("shortcut", name)) => Some(Self::Shortcut(name.into())),
            Some(("browser", bundle)) => Some(Self::Browser(bundle.into())),
            None if id == "settings" => Some(Self::Settings),
            None if id == "launch-at-login" => Some(Self::LaunchAtLogin),
            None if id == "quit" => Some(Self::Quit),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
struct Browser {
    name: String,
    bundle: String,
    current: bool,
}

/// What the menu shows beyond the snapshot. Features answer it each time the menu opens.
#[derive(Default)]
pub struct Live {
    checked: HashMap<FeatureId, bool>,
    shortcuts: Vec<String>,
    browsers: Vec<Browser>,
}

impl Live {
    /// Browsers stay, because the list rarely changes and the next answer replaces it.
    pub fn forget(&mut self) {
        self.checked.clear();
        self.shortcuts.clear();
    }

    pub fn answer(&mut self, id: FeatureId, answer: &str) {
        match id {
            FeatureId::RunShortcutsMenu => self.shortcuts = serde_json::from_str(answer).unwrap_or_default(),
            FeatureId::DefaultBrowser => self.browsers = serde_json::from_str(answer).unwrap_or_default(),
            _ => {
                self.checked.insert(id, answer == "on");
            }
        }
    }
}

/// What to ask before showing the menu, as arguments for each feature.
pub fn questions(features: &[FeatureState], frontmost: Option<&str>) -> Vec<(FeatureId, Value)> {
    let question = |id| match id {
        FeatureId::RunShortcutsMenu => Some(json!({"list": "menu", "front": frontmost})),
        FeatureId::DefaultBrowser => Some(json!({"list": true})),
        id if CHECKED.contains(&id) => Some(json!({"state": "get"})),
        _ => None,
    };
    features.iter().filter(|state| state.enabled).filter_map(|state| Some((state.id, question(state.id)?))).collect()
}

/// Whether the display stays on in the running session. One with another process id is from before a crash.
fn awake(state: &FeatureState) -> Option<bool> {
    let session = state.options.get("session")?;
    (session.get("pid")?.as_u64()? == u64::from(std::process::id())).then_some(session.get("display")?.as_bool()?)
}

/// Whether the menu bar icon should show that the Mac is kept awake.
pub fn shows_awake_icon(features: &[FeatureState]) -> bool {
    features.iter().any(|state| {
        state.id == FeatureId::KeepAwake && state.enabled && awake(state).is_some() && is_on(state, "active-icon")
    })
}

fn is_on(state: &FeatureState, option: &str) -> bool {
    state.options.get(option).and_then(Value::as_bool).unwrap_or(false)
}

/// Catalog order keeps each group together, so a heading goes in wherever the group changes.
pub fn menu(features: &[FeatureState], live: &Live, frontmost: Option<&str>, launch_at_login: bool) -> Vec<TrayItem> {
    let mut items = Vec::new();
    let enabled = || features.iter().filter(|state| state.enabled && state.id.descriptor().kind == Kind::Action);
    let needed_app = |id: FeatureId| CONTEXTUAL.iter().find(|(feature, _)| *feature == id).map(|(_, app)| *app);

    for state in enabled().filter(|state| needed_app(state.id).is_some_and(|app| Some(app) == frontmost)) {
        items.append(&mut rows(state, live));
    }
    let mut group = None;
    for state in enabled().filter(|state| needed_app(state.id).is_none()) {
        let mut rows = rows(state, live);
        if rows.is_empty() {
            continue;
        }
        let next = state.id.descriptor().group;
        if group.replace(next) != Some(next) {
            if !items.is_empty() {
                items.push(TrayItem::Separator);
            }
            items.push(TrayItem::action("heading", names::group(next)).enabled(false));
        }
        items.append(&mut rows);
    }
    if !items.is_empty() {
        items.push(TrayItem::Separator);
    }
    items.push(TrayItem::action("settings", "Settings…"));
    items.push(TrayItem::check("launch-at-login", "Launch at login", launch_at_login));
    items.push(TrayItem::Separator);
    items.push(TrayItem::action("quit", "Quit Nitfix"));
    items
}

fn rows(state: &FeatureState, live: &Live) -> Vec<TrayItem> {
    let entry = state.id.descriptor();
    let run = format!("run:{}", entry.slug);
    let item = match state.id {
        FeatureId::RunShortcutsMenu => return shortcut_rows(state, live),
        FeatureId::DefaultBrowser => return browser_rows(state, live),
        FeatureId::KeepAwake => match awake(state) {
            Some(true) => TrayItem::check(run, "Keep the Mac awake (display stays on)", true),
            Some(false) => TrayItem::check(run, "Keep the Mac awake (display may sleep)", true),
            None => TrayItem::check(run, entry.title, false),
        },
        FeatureId::ShortcutInspector => TrayItem::action(run, format!("{}…", entry.title)),
        id if CHECKED.contains(&id) => TrayItem::check(run, entry.title, live.checked.get(&id) == Some(&true)),
        _ => TrayItem::action(run, entry.title),
    };
    vec![match state.hotkey.and_then(hotkey::to_shortcut) {
        Some(shortcut) => item.key_equivalent(shortcut),
        None => item,
    }]
}

fn shortcut_rows(state: &FeatureState, live: &Live) -> Vec<TrayItem> {
    let none_chosen = match state.options.get("shortcuts") {
        Some(Value::String(names)) => names.trim().is_empty(),
        Some(Value::Array(names)) => names.is_empty(),
        _ => true,
    };
    if none_chosen {
        return vec![TrayItem::action(format!("options:{}", state.id.slug()), "Choose favorite shortcuts…")];
    }
    let rows: Vec<_> = live.shortcuts.iter().map(|name| TrayItem::action(format!("shortcut:{name}"), name)).collect();
    if is_on(state, "submenu") && !rows.is_empty() { vec![TrayItem::submenu("Run a shortcut", rows)] } else { rows }
}

/// The option puts the browsers in the menu itself. Without it they are one level down.
fn browser_rows(state: &FeatureState, live: &Live) -> Vec<TrayItem> {
    let rows: Vec<_> = live
        .browsers
        .iter()
        .map(|browser| TrayItem::check(format!("browser:{}", browser.bundle), &browser.name, browser.current))
        .collect();
    if is_on(state, "show-browsers") || rows.is_empty() {
        rows
    } else {
        vec![TrayItem::submenu("Default browser", rows)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nitfix_core::CATALOG;

    fn on(id: FeatureId, hotkey: Option<&str>) -> FeatureState {
        FeatureState {
            id,
            enabled: true,
            hotkey: hotkey.map(|text| hotkey::parse(text).unwrap()),
            options: Value::Null,
            specs: Vec::new(),
            problem: None,
        }
    }

    fn picks(items: &[TrayItem]) -> Vec<Pick> {
        let id = |item: &TrayItem| match item {
            TrayItem::Action { id, .. } | TrayItem::Check { id, .. } => Pick::from_id(id),
            TrayItem::KeyEquivalent { item, .. } => match &**item {
                TrayItem::Action { id, .. } => Pick::from_id(id),
                _ => None,
            },
            _ => None,
        };
        items.iter().filter_map(id).collect()
    }

    #[test]
    fn mail_action_needs_mail_in_front() {
        let features = [on(FeatureId::MailCopyLink, None)];
        let run = Pick::Run(FeatureId::MailCopyLink);
        assert!(picks(&menu(&features, &Live::default(), Some("com.apple.mail"), false)).contains(&run));
        assert!(!picks(&menu(&features, &Live::default(), Some("com.apple.Notes"), false)).contains(&run));
        assert!(!picks(&menu(&features, &Live::default(), None, false)).contains(&run));
    }

    #[test]
    fn only_enabled_actions_are_listed_and_hotkeys_show() {
        let mut features: Vec<_> = CATALOG.iter().map(|entry| on(entry.id, None)).collect();
        let first = CATALOG.iter().find(|entry| entry.kind == Kind::Action).unwrap().id;
        features[first as usize].enabled = false;
        features[FeatureId::DarkModeToggle as usize].hotkey = Some(hotkey::parse("cmd+alt+d").unwrap());
        let items = menu(&features, &Live::default(), None, true);
        for pick in picks(&items) {
            if let Pick::Run(id) = pick {
                assert!(id != first && id.descriptor().kind == Kind::Action, "{id:?}");
            }
        }
        let shortcuts: Vec<_> =
            items.iter().filter_map(TrayItem::key_equivalent_shortcut).map(ToString::to_string).collect();
        assert_eq!(shortcuts, ["alt+super+d"]);
    }

    fn with(id: FeatureId, options: Value) -> FeatureState {
        FeatureState { options, ..on(id, None) }
    }

    /// Each row as its id, with a mark when checked. A submenu is its title and rows.
    fn shape(items: &[TrayItem]) -> Vec<String> {
        let row = |item: &TrayItem| match item {
            TrayItem::Action { id, .. } => vec![id.clone()],
            TrayItem::Check { id, checked, .. } => vec![format!("{id}{}", if *checked { " ✓" } else { "" })],
            TrayItem::Submenu { label, items, .. } => {
                std::iter::once(format!("{label} >")).chain(shape(items)).collect()
            }
            _ => Vec::new(),
        };
        items.iter().flat_map(row).collect()
    }

    #[test]
    fn favorites_show_as_rows_or_a_submenu_and_run_by_name() {
        let mut live = Live::default();
        live.answer(FeatureId::RunShortcutsMenu, r#"["Resize: small", "Log water"]"#);
        let flat = with(FeatureId::RunShortcutsMenu, json!({"shortcuts": "Resize: small, Log water"}));
        assert_eq!(shape(&rows(&flat, &live)), ["shortcut:Resize: small", "shortcut:Log water"]);
        assert_eq!(Pick::from_id("shortcut:Resize: small"), Some(Pick::Shortcut("Resize: small".into())));
        let nested = with(FeatureId::RunShortcutsMenu, json!({"shortcuts": ["Log water"], "submenu": true}));
        assert_eq!(shape(&rows(&nested, &live))[0], "Run a shortcut >");
        live.forget();
        assert!(rows(&nested, &live).is_empty(), "another app is active");
        let empty = with(FeatureId::RunShortcutsMenu, Value::Null);
        assert_eq!(shape(&rows(&empty, &live)), ["options:run-shortcuts-menu"]);
    }

    #[test]
    fn browsers_mark_the_current_one() {
        let mut live = Live::default();
        live.answer(
            FeatureId::DefaultBrowser,
            r#"[{"name":"Safari","bundle":"com.apple.Safari","path":"/x","current":true},{"name":"Firefox","bundle":"org.mozilla.firefox","path":"/y","current":false}]"#,
        );
        let listed = with(FeatureId::DefaultBrowser, json!({"show-browsers": true}));
        assert_eq!(shape(&rows(&listed, &live)), ["browser:com.apple.Safari ✓", "browser:org.mozilla.firefox"]);
        assert_eq!(shape(&rows(&on(FeatureId::DefaultBrowser, None), &live))[0], "Default browser >");
    }

    #[test]
    fn a_session_from_before_a_crash_does_not_count_as_awake() {
        let session = |pid: u32| {
            with(FeatureId::KeepAwake, json!({"active-icon": true, "session": {"pid": pid, "display": false}}))
        };
        let (now, old) = (session(std::process::id()), session(1));
        assert_eq!(shape(&rows(&now, &Live::default())), ["run:keep-awake ✓"]);
        assert_eq!(shape(&rows(&old, &Live::default())), ["run:keep-awake"]);
        assert!(shows_awake_icon(&[now]) && !shows_awake_icon(&[old]));
    }

    #[test]
    fn an_unanswered_toggle_has_no_checkmark() {
        let state = on(FeatureId::GrayscaleToggle, None);
        let mut live = Live::default();
        assert_eq!(shape(&rows(&state, &live)), ["run:grayscale-toggle"]);
        live.answer(state.id, "on");
        assert_eq!(shape(&rows(&state, &live)), ["run:grayscale-toggle ✓"]);
        live.forget();
        assert_eq!(shape(&rows(&state, &live)), ["run:grayscale-toggle"]);
    }

    #[test]
    fn only_enabled_features_with_an_answer_are_asked() {
        let off = FeatureState { enabled: false, ..on(FeatureId::TrueToneToggle, None) };
        let features = [on(FeatureId::GrayscaleToggle, None), off, on(FeatureId::SleepDisplays, None)];
        assert_eq!(questions(&features, None), [(FeatureId::GrayscaleToggle, json!({"state": "get"}))]);
    }
}
