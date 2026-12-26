use super::{names, options};
use nitfix_core::{
    CATALOG, FeatureId, Group, Kind, Permission,
    ipc::FeatureState,
    settings::{Control, Hotkey},
};
use rune::LoginItemStatus;
use rune_kit::ShortcutRecorderState;
use serde_json::{Map, Value};
use std::{
    collections::{BTreeSet, HashMap},
    path::PathBuf,
    sync::Arc,
};

/// What the window asks the app to do. State changes at once; the engine's next snapshot corrects it.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// The whole choice of the first screen.
    TurnOn(Vec<FeatureId>),
    Enable(FeatureId, bool),
    SetOptions(FeatureId, Value),
    SetHotkey(FeatureId, Option<Hotkey>),
    AllowPermission(Permission),
    /// Opens the system's list of Finder extensions.
    ShowFinderExtension,
    /// Rereads the permissions and the Finder extension. Answers with [`State::set_access`].
    RefreshAccess,
    /// Keeps rereading them while the permission step is on screen, so it follows System Settings.
    WatchAccess(bool),
    LaunchAtLogin(bool),
    OpenLoginSettings,
    ShowWindow,
    /// Reads the app's bundle id and answers with [`State::add_app`].
    ReadApp {
        slot: Slot,
        path: PathBuf,
    },
    /// Looks up display names and answers with [`State::name_apps`].
    NameApps(Vec<String>),
}

/// A feature and the key of one of its options.
pub type Slot = (FeatureId, String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Screen {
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
#[derive(Default)]
pub(super) struct Access {
    pub allowed: Vec<Permission>,
    pub finder_extension: bool,
}

/// Something an enabled feature cannot work without.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Need {
    Permission(Permission),
    FinderExtension,
}

pub struct State {
    pub(super) screen: Screen,
    pub(super) features: Arc<Vec<FeatureState>>,
    /// Unknown until the first answer, so nothing is reported missing too early.
    pub(super) access: Option<Access>,
    pub(super) login: LoginItemStatus,
    pub(super) notice: Option<String>,
    pub(super) expanded: BTreeSet<FeatureId>,
    pub(super) recorders: HashMap<FeatureId, ShortcutRecorderState>,
    pub(super) open_choice: Option<Slot>,
    pub(super) app_names: HashMap<String, String>,
    send: Box<dyn Fn(Command)>,
}

impl State {
    pub fn new(first_run: bool, send: impl Fn(Command) + 'static) -> Self {
        let recommended = || CATALOG.iter().filter(|entry| entry.recommended).map(|entry| entry.id).collect();
        Self {
            screen: if first_run { Screen::Welcome { fixes: recommended(), login: true } } else { Screen::Settings },
            features: Arc::default(),
            access: None,
            login: LoginItemStatus::Disabled,
            notice: None,
            expanded: BTreeSet::new(),
            recorders: HashMap::new(),
            open_choice: None,
            app_names: HashMap::new(),
            send: Box::new(send),
        }
    }

    pub(super) fn send(&self, command: Command) {
        (self.send)(command);
    }

    pub(super) fn feature(&self, id: FeatureId) -> Option<&FeatureState> {
        self.features.binary_search_by_key(&id, |state| state.id).ok().map(|index| &self.features[index])
    }

    fn feature_mut(&mut self, id: FeatureId) -> Option<&mut FeatureState> {
        let index = self.features.binary_search_by_key(&id, |state| state.id).ok()?;
        Some(&mut Arc::make_mut(&mut self.features)[index])
    }

    /// Takes a snapshot in catalog order.
    pub fn set_features(&mut self, features: Arc<Vec<FeatureState>>) {
        self.features = features;
        let shown: Vec<_> = self.expanded.iter().copied().collect();
        for id in shown {
            self.load_editors(id);
        }
    }

    pub fn set_access(&mut self, allowed: Vec<Permission>, finder_extension: bool) {
        self.access = Some(Access { allowed, finder_extension });
    }

    pub fn set_login(&mut self, login: LoginItemStatus) {
        self.login = login;
    }

    pub fn set_notice(&mut self, notice: String) {
        self.notice = Some(notice);
    }

    pub fn screen(&self) -> &Screen {
        &self.screen
    }

    pub(super) fn choose(&mut self, id: FeatureId) {
        if let Screen::Welcome { fixes, .. } = &mut self.screen
            && !fixes.remove(&id)
        {
            fixes.insert(id);
        }
    }

    pub(super) fn choose_login(&mut self, on: bool) {
        if let Screen::Welcome { login, .. } = &mut self.screen {
            *login = on;
        }
    }

    /// An entry waiting for approval is registered too.
    pub(super) fn is_registered(&self) -> bool {
        self.login.is_enabled() || self.login == LoginItemStatus::RequiresApproval
    }

    pub(super) fn launch_at_login(&mut self, on: bool) {
        self.login = if on { LoginItemStatus::Enabled } else { LoginItemStatus::Disabled };
        self.send(Command::LaunchAtLogin(on));
    }

    /// Turns on the chosen fixes and everything that waits for a click.
    pub fn confirm(&mut self) {
        let Screen::Welcome { fixes, login } = std::mem::replace(&mut self.screen, Screen::Access) else { return };
        let wanted = |id: &FeatureId| id.descriptor().kind != Kind::Behavior || fixes.contains(id);
        let ids: Vec<_> = CATALOG.iter().map(|entry| entry.id).filter(wanted).collect();
        for state in Arc::make_mut(&mut self.features) {
            state.enabled |= wanted(&state.id);
        }
        self.send(Command::TurnOn(ids));
        if login != self.is_registered() {
            self.launch_at_login(login);
        }
        if self.missing().is_empty() {
            self.screen = Screen::Settings;
        } else {
            self.send(Command::WatchAccess(true));
        }
    }

    /// Everything the enabled features need, most needed first.
    pub(super) fn needs(&self) -> Vec<Need> {
        let enabled = || self.features.iter().filter(|state| state.enabled).map(|state| state.id.descriptor());
        let permissions = names::PERMISSIONS
            .into_iter()
            .filter(|permission| enabled().any(|entry| entry.needs.contains(permission)))
            .map(Need::Permission);
        let extension = enabled().any(|entry| entry.kind == Kind::FinderItem).then_some(Need::FinderExtension);
        permissions.chain(extension).collect()
    }

    pub(super) fn has(&self, need: Need) -> bool {
        self.access.as_ref().is_none_or(|access| match need {
            Need::Permission(permission) => access.allowed.contains(&permission),
            Need::FinderExtension => access.finder_extension,
        })
    }

    pub(super) fn missing(&self) -> Vec<Need> {
        let mut needs = self.needs();
        needs.retain(|need| !self.has(*need));
        needs
    }

    /// The window is closing. An unconfirmed first screen stays for the next time.
    pub fn leave(&mut self) {
        self.open_choice = None;
        if self.screen == Screen::Access {
            self.screen = Screen::Settings;
            self.send(Command::WatchAccess(false));
        }
    }

    /// Rereads what can change in System Settings while the window is in the background.
    pub fn refresh(&self) {
        self.send(Command::RefreshAccess);
    }

    pub fn show_window(&self) {
        self.send(Command::ShowWindow);
    }

    pub(super) fn enable(&mut self, id: FeatureId, on: bool) {
        let Some(state) = self.feature_mut(id) else { return };
        state.enabled = on;
        state.problem = None;
        if !on {
            self.expanded.remove(&id);
        }
        self.send(Command::Enable(id, on));
    }

    pub fn expand(&mut self, id: FeatureId, on: bool) {
        self.open_choice = None;
        if on {
            self.expanded.insert(id);
            self.load_editors(id);
        } else {
            self.expanded.remove(&id);
        }
    }

    pub(super) fn set_option(&mut self, slot: &Slot, value: Value) {
        let (id, key) = slot;
        let Some(state) = self.feature_mut(*id) else { return };
        if !state.options.is_object() {
            state.options = Value::Object(Map::new());
        }
        state.options[key.as_str()] = value;
        let options = state.options.clone();
        self.send(Command::SetOptions(*id, options));
    }

    pub(super) fn set_hotkey(&mut self, id: FeatureId, hotkey: Option<Hotkey>) {
        if let Some(state) = self.feature_mut(id) {
            state.hotkey = hotkey;
            self.send(Command::SetHotkey(id, hotkey));
        }
    }

    pub fn add_app(&mut self, slot: &Slot, bundle: String, name: String) {
        self.app_names.insert(bundle.clone(), name);
        let Some(state) = self.feature(slot.0) else { return };
        let mut apps = options::apps(state, &slot.1);
        if !apps.contains(&bundle) {
            apps.push(bundle);
            self.set_option(slot, apps.into());
        }
    }

    pub(super) fn remove_app(&mut self, slot: &Slot, bundle: &str) {
        let Some(state) = self.feature(slot.0) else { return };
        let mut apps = options::apps(state, &slot.1);
        apps.retain(|kept| kept != bundle);
        self.set_option(slot, apps.into());
    }

    pub fn name_apps(&mut self, names: Vec<(String, String)>) {
        self.app_names.extend(names);
    }

    /// Fills what the options of an expanded feature show, leaving a recorder in use alone.
    fn load_editors(&mut self, id: FeatureId) {
        let Some(state) = self.feature(id) else { return };
        let mut unnamed: Vec<String> = Vec::new();
        for spec in &state.specs {
            if matches!(spec.control, Control::AppList) {
                unnamed.extend(options::apps(state, &spec.key));
            }
        }
        let saved = state.hotkey.and_then(crate::hotkey::to_shortcut);
        let recorder = self.recorders.entry(id).or_default();
        if !recorder.is_recording() && recorder.shortcut() != saved.as_ref() {
            *recorder = ShortcutRecorderState::new(saved);
        }
        unnamed.retain(|bundle| !self.app_names.contains_key(bundle));
        if !unnamed.is_empty() {
            self.send(Command::NameApps(unnamed));
        }
    }

    pub(super) fn members(&self, group: Group) -> impl Iterator<Item = &FeatureState> {
        self.features.iter().filter(move |state| state.id.descriptor().group == group)
    }
}
