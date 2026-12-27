use super::names;
use crate::hotkey;
use nitfix_core::{CATALOG, FeatureId, Kind, Permission, ipc::FeatureState, settings::Hotkey};
use nitfix_platform::ui::LoginItem;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    collections::{BTreeSet, HashSet},
    mem,
    sync::Arc,
};

/// What a person did in the menu or a window.
#[derive(Debug, Deserialize)]
#[serde(tag = "event", rename_all = "kebab-case")]
pub enum Event {
    /// The app is on screen and wants its first model.
    Started,
    /// The menu is about to open.
    MenuOpened,
    Run {
        id: FeatureId,
    },
    /// Selects or clears a fix on the first screen.
    Choose {
        id: FeatureId,
    },
    ChooseLogin,
    Confirm,
    /// A window became the key window.
    Focused,
    /// A window closed, or the permission step is done.
    Closed,
    Enable {
        id: FeatureId,
        on: bool,
    },
    SetOption {
        id: FeatureId,
        key: String,
        value: Value,
    },
    SetHotkey {
        id: FeatureId,
        hotkey: Option<Hotkey>,
    },
    /// Asks macOS for a permission and opens the right place in System Settings.
    Allow {
        need: Need,
    },
    LaunchAtLogin {
        on: bool,
    },
    OpenLoginSettings,
    /// Something went wrong on the Swift side.
    Report {
        message: String,
    },
    DismissNotice,
    Quit,
}

/// What the state asks the app to do. The state changes at once; the engine's next snapshot corrects it.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// The whole choice of the first screen.
    TurnOn(Vec<FeatureId>),
    Enable(FeatureId, bool),
    SetOptions(FeatureId, Value),
    SetHotkey(FeatureId, Option<Hotkey>),
    Allow(Need),
    /// Rereads the permissions and the Finder extension. Answers with [`State::set_access`].
    RefreshAccess,
    /// Keeps rereading them while the permission step is on screen, so it follows System Settings.
    WatchAccess(bool),
    LaunchAtLogin(bool),
    OpenLoginSettings,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Screen {
    /// Before the person confirmed anything, with what is selected so far.
    Welcome {
        fixes: BTreeSet<FeatureId>,
        login: bool,
    },
    /// Right after the choice: what macOS still has to allow.
    Access,
    Settings,
}

/// What macOS lets Nitfix do.
struct Access {
    allowed: Vec<Permission>,
    finder_extension: bool,
}

/// Something an enabled feature cannot work without.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Need {
    Accessibility,
    ScreenRecording,
    Automation,
    FinderExtension,
}

impl Need {
    pub(super) fn of(permission: Permission) -> Self {
        match permission {
            Permission::Accessibility => Self::Accessibility,
            Permission::ScreenRecording => Self::ScreenRecording,
            Permission::Automation => Self::Automation,
        }
    }

    /// `None` for the Finder extension, which has a switch of its own.
    pub fn permission(self) -> Option<Permission> {
        match self {
            Self::Accessibility => Some(Permission::Accessibility),
            Self::ScreenRecording => Some(Permission::ScreenRecording),
            Self::Automation => Some(Permission::Automation),
            Self::FinderExtension => None,
        }
    }
}

pub struct State {
    pub(super) screen: Screen,
    pub(super) features: Arc<Vec<FeatureState>>,
    /// Unknown until the first answer, so nothing is reported missing too early.
    access: Option<Access>,
    pub(super) login: LoginItem,
    pub(super) notice: Option<String>,
    /// Features that answered that they are on, since the menu last opened.
    pub(super) on: HashSet<FeatureId>,
    commands: Vec<Command>,
}

impl State {
    /// `features` is a snapshot in catalog order.
    pub fn new(first_run: bool, features: Arc<Vec<FeatureState>>) -> Self {
        let recommended = || CATALOG.iter().filter(|entry| entry.recommended).map(|entry| entry.id).collect();
        Self {
            screen: if first_run { Screen::Welcome { fixes: recommended(), login: true } } else { Screen::Settings },
            features,
            access: None,
            login: LoginItem::Off,
            notice: None,
            on: HashSet::new(),
            commands: Vec::new(),
        }
    }

    /// What to do since the last call.
    pub fn take_commands(&mut self) -> Vec<Command> {
        mem::take(&mut self.commands)
    }

    pub fn handle(&mut self, event: Event) {
        match event {
            // The app itself answers these.
            Event::Started | Event::MenuOpened | Event::Run { .. } | Event::Quit => {}
            Event::Choose { id } => {
                if let Screen::Welcome { fixes, .. } = &mut self.screen
                    && !fixes.remove(&id)
                {
                    fixes.insert(id);
                }
            }
            Event::ChooseLogin => {
                if let Screen::Welcome { login, .. } = &mut self.screen {
                    *login = !*login;
                }
            }
            Event::Confirm => self.confirm(),
            Event::Focused => self.commands.push(Command::RefreshAccess),
            // An unconfirmed first screen stays for the next time.
            Event::Closed => {
                if self.screen == Screen::Access {
                    self.screen = Screen::Settings;
                    self.commands.push(Command::WatchAccess(false));
                }
            }
            Event::Enable { id, on } => {
                self.change(id, |state| {
                    state.enabled = on;
                    state.problem = None;
                });
                self.commands.push(Command::Enable(id, on));
            }
            Event::SetOption { id, key, value } => {
                let options = self.change(id, |state| {
                    if !state.options.is_object() {
                        state.options = Value::Object(Map::new());
                    }
                    state.options[key.as_str()] = value;
                    state.options.clone()
                });
                self.commands.extend(options.map(|options| Command::SetOptions(id, options)));
            }
            Event::SetHotkey { id, hotkey } => match hotkey.map_or(Ok(()), hotkey::check) {
                Ok(()) => {
                    self.change(id, |state| state.hotkey = hotkey);
                    self.commands.push(Command::SetHotkey(id, hotkey));
                }
                Err(error) => self.notice = Some(error.to_string()),
            },
            Event::Allow { need } => self.commands.push(Command::Allow(need)),
            Event::LaunchAtLogin { on } => self.launch_at_login(on),
            Event::OpenLoginSettings => self.commands.push(Command::OpenLoginSettings),
            Event::Report { message } => self.notice = Some(message),
            Event::DismissNotice => self.notice = None,
        }
    }

    fn change<R>(&mut self, id: FeatureId, change: impl FnOnce(&mut FeatureState) -> R) -> Option<R> {
        let index = self.features.binary_search_by_key(&id, |state| state.id).ok()?;
        Some(change(&mut Arc::make_mut(&mut self.features)[index]))
    }

    /// Takes a snapshot in catalog order.
    pub fn set_features(&mut self, features: Arc<Vec<FeatureState>>) {
        self.features = features;
    }

    pub fn set_access(&mut self, allowed: Vec<Permission>, finder_extension: bool) {
        self.access = Some(Access { allowed, finder_extension });
    }

    pub fn set_login(&mut self, login: LoginItem) {
        self.login = login;
    }

    pub fn set_notice(&mut self, notice: String) {
        self.notice = Some(notice);
    }

    /// The menu opens and asks again what is on.
    pub fn forget_answers(&mut self) {
        self.on.clear();
    }

    pub fn set_on(&mut self, id: FeatureId) {
        self.on.insert(id);
    }

    /// An entry waiting for approval is registered too.
    pub(super) fn is_registered(&self) -> bool {
        self.login != LoginItem::Off
    }

    fn launch_at_login(&mut self, on: bool) {
        self.login = if on { LoginItem::On } else { LoginItem::Off };
        self.commands.push(Command::LaunchAtLogin(on));
    }

    /// Turns on the chosen fixes and everything that waits for a click.
    fn confirm(&mut self) {
        let Screen::Welcome { fixes, login } = &mut self.screen else { return };
        let (fixes, login) = (mem::take(fixes), *login);
        self.screen = Screen::Access;
        let wanted = |id: &FeatureId| id.descriptor().kind != Kind::Behavior || fixes.contains(id);
        let ids: Vec<_> = CATALOG.iter().map(|entry| entry.id).filter(wanted).collect();
        for state in Arc::make_mut(&mut self.features) {
            state.enabled |= wanted(&state.id);
        }
        self.commands.push(Command::TurnOn(ids));
        if login != self.is_registered() {
            self.launch_at_login(login);
        }
        if self.missing() {
            self.commands.push(Command::WatchAccess(true));
        } else {
            self.screen = Screen::Settings;
        }
    }

    /// Everything the enabled features need, most needed first.
    pub(super) fn needs(&self) -> Vec<Need> {
        let enabled = || self.features.iter().filter(|state| state.enabled).map(|state| state.id.descriptor());
        let permissions = names::PERMISSIONS
            .into_iter()
            .filter(|permission| enabled().any(|entry| entry.needs.contains(permission)))
            .map(Need::of);
        let extension = enabled().any(|entry| entry.kind == Kind::FinderItem).then_some(Need::FinderExtension);
        permissions.chain(extension).collect()
    }

    pub(super) fn has(&self, need: Need) -> bool {
        self.access.as_ref().is_none_or(|access| match need.permission() {
            Some(permission) => access.allowed.contains(&permission),
            None => access.finder_extension,
        })
    }

    fn missing(&self) -> bool {
        self.needs().into_iter().any(|need| !self.has(need))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use nitfix_core::settings::{Control, OptionSpec};
    use serde_json::json;

    const ALL: [Permission; 3] = names::PERMISSIONS;

    pub fn features(enabled: bool) -> Vec<FeatureState> {
        let state = |entry: &nitfix_core::Descriptor| FeatureState {
            id: entry.id,
            enabled,
            hotkey: None,
            options: Value::Null,
            specs: Vec::new(),
            problem: None,
        };
        let mut features: Vec<_> = CATALOG.iter().map(state).collect();
        let color = &mut features[FeatureId::PickColor as usize];
        color.hotkey = hotkey::parse("cmd+alt+c").ok();
        color.options = json!({"kept": 1});
        let choices = vec![("hex".into(), "Hex".into()), ("rgb".into(), "RGB".into())];
        let control = Control::Choice { default: "hex".into(), choices };
        color.specs = vec![OptionSpec { key: "format".into(), label: "Copy as".into(), control }];
        let quit = &mut features[FeatureId::QuitOnLastWindow as usize];
        quit.options = json!({"excluded-apps": ["com.apple.TextEdit"]});
        let (key, label) = ("excluded-apps".into(), "Never quit these apps".into());
        quit.specs = vec![OptionSpec { key, label, control: Control::AppList }];
        features
    }

    /// Everything turned on and allowed.
    pub fn settings() -> State {
        let mut state = State::new(false, features(true).into());
        state.set_access(ALL.into(), true);
        state
    }

    /// Before the first choice, with nothing allowed yet.
    fn first_run() -> State {
        let mut state = State::new(true, features(false).into());
        state.set_access(Vec::new(), false);
        state
    }

    /// Sends an event the way Swift writes it.
    fn send(state: &mut State, event: Value) -> Vec<Command> {
        state.handle(serde_json::from_value(event).unwrap());
        state.take_commands()
    }

    fn missing(state: &State) -> Vec<Need> {
        state.model().needs.iter().filter(|need| !need.on).map(|need| need.id).collect()
    }

    #[test]
    fn the_first_screen_changes_nothing_before_the_button() {
        let mut state = first_run();
        let selected = |state: &State| -> Vec<_> {
            let model = state.model();
            model.fixes.iter().flat_map(|section| &section.rows).filter(|row| row.on).map(|row| row.id).collect()
        };
        let recommended: Vec<_> = CATALOG.iter().filter(|entry| entry.recommended).map(|entry| entry.slug).collect();
        assert_eq!(selected(&state), recommended);
        for event in [
            json!({"event": "choose", "id": "finder-cut-paste"}),
            json!({"event": "choose-login"}),
            json!({"event": "closed"}),
        ] {
            assert_eq!(send(&mut state, event), []);
        }
        assert_eq!(selected(&state), recommended[1..], "the choice was lost");
        assert!(!state.model().choose_login && !state.model().login && state.model().menu.is_empty());
        assert_eq!(state.model().screen, "welcome");
    }

    #[test]
    fn turning_on_enables_the_choice_and_everything_that_waits_for_a_click() {
        let mut state = first_run();
        for id in ["finder-cut-paste", "screenshot-copy"] {
            send(&mut state, json!({"event": "choose", "id": id}));
        }
        let wanted = |entry: &&nitfix_core::Descriptor| match entry.id {
            FeatureId::FinderCutPaste => false,
            FeatureId::ScreenshotCopy => true,
            _ => entry.recommended || entry.kind != Kind::Behavior,
        };
        let ids: Vec<_> = CATALOG.iter().filter(wanted).map(|entry| entry.id).collect();
        assert_eq!(
            send(&mut state, json!({"event": "confirm"})),
            [Command::TurnOn(ids), Command::LaunchAtLogin(true), Command::WatchAccess(true)]
        );
        assert_eq!(state.model().screen, "access");
        assert_eq!(send(&mut state, json!({"event": "confirm"})), [], "a double click chose twice");
        assert_eq!(state.model().screen, "access");
    }

    #[test]
    fn launch_at_login_can_be_declined_on_the_first_screen() {
        let mut state = first_run();
        send(&mut state, json!({"event": "choose-login"}));
        let commands = send(&mut state, json!({"event": "confirm"}));
        assert!(!commands.iter().any(|command| matches!(command, Command::LaunchAtLogin(_))));
    }

    #[test]
    fn the_permission_step_offers_each_missing_need_until_it_is_met() {
        let mut state = first_run();
        send(&mut state, json!({"event": "confirm"}));
        let all = [Need::Accessibility, Need::ScreenRecording, Need::Automation, Need::FinderExtension];
        assert_eq!(missing(&state), all);
        for (need, id) in all.iter().zip(["accessibility", "screen-recording", "automation", "finder-extension"]) {
            assert_eq!(send(&mut state, json!({"event": "allow", "need": id})), [Command::Allow(*need)]);
        }
        state.set_access(ALL.into(), true);
        assert_eq!(missing(&state), []);
        assert_eq!(state.model().screen, "access", "it must not vanish while someone reads it");
        assert_eq!(send(&mut state, json!({"event": "closed"})), [Command::WatchAccess(false)]);
        assert_eq!(state.model().screen, "settings");
    }

    #[test]
    fn nothing_missing_skips_the_permission_step() {
        let mut state = first_run();
        state.set_access(ALL.into(), true);
        let commands = send(&mut state, json!({"event": "confirm"}));
        assert!(!commands.contains(&Command::WatchAccess(true)));
        assert_eq!(state.model().screen, "settings");
    }

    #[test]
    fn only_what_enabled_features_miss_is_reported() {
        let mut state = settings();
        assert_eq!(missing(&state), []);
        state.set_access(vec![Permission::Accessibility, Permission::Automation], true);
        assert_eq!(missing(&state), [Need::ScreenRecording]);
        for id in ["capture-text", "scan-code-screen"] {
            send(&mut state, json!({"event": "enable", "id": id, "on": false}));
        }
        assert_eq!(missing(&state), [], "nothing enabled needs it any more");
    }

    #[test]
    fn a_failed_feature_says_why_until_it_is_tried_again() {
        let mut state = settings();
        let mut features = features(true);
        features[FeatureId::KeepAwake as usize].problem = Some("macOS said no.".into());
        state.set_features(features.into());
        let problem = |state: &State| state.model().actions[0].rows[0].problem.clone();
        assert_eq!(problem(&state).as_deref(), Some("macOS said no."));
        let commands = send(&mut state, json!({"event": "enable", "id": "keep-awake", "on": true}));
        assert_eq!(commands, [Command::Enable(FeatureId::KeepAwake, true)]);
        assert_eq!(problem(&state), None);
    }

    #[test]
    fn a_missing_permission_is_not_repeated_on_the_features() {
        let mut state = settings();
        let mut features = features(true);
        features[FeatureId::CaptureText as usize].problem = Some("Needs permission: Screen recording".into());
        state.set_features(features.into());
        let shown = |state: &State| state.model().actions[1].rows[0].problem.is_some();
        assert!(shown(&state));
        state.set_access(vec![Permission::Accessibility], true);
        assert!(!shown(&state));
    }

    #[test]
    fn an_option_keeps_the_others() {
        let event = json!({"event": "set-option", "id": "pick-color", "key": "format", "value": "rgb"});
        let options = json!({"format": "rgb", "kept": 1});
        assert_eq!(send(&mut settings(), event), [Command::SetOptions(FeatureId::PickColor, options)]);
    }

    #[test]
    fn a_shortcut_that_would_break_typing_is_refused_with_a_reason() {
        let mut state = settings();
        let event = |command: bool| {
            let mods =
                json!({"command": command, "shift": false, "option": false, "control": false, "function": false});
            json!({"event": "set-hotkey", "id": "keep-awake", "hotkey": {"key": 40, "mods": mods}})
        };
        assert_eq!(send(&mut state, event(false)), []);
        assert!(state.model().notice.is_some());
        send(&mut state, json!({"event": "dismiss-notice"}));
        assert_eq!(send(&mut state, event(true)).len(), 1);
        assert_eq!(state.model().notice, None);
        assert_eq!(state.model().menu[0][0].shortcut.as_ref().map(|shortcut| shortcut.text.as_str()), Some("⌘K"));
        let clear = json!({"event": "set-hotkey", "id": "keep-awake", "hotkey": null});
        assert_eq!(send(&mut state, clear), [Command::SetHotkey(FeatureId::KeepAwake, None)]);
    }
}
