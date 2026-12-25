use super::{names, options};
use nitfix_core::{
    FeatureId, Group, Kind, Permission,
    ipc::FeatureState,
    settings::{Control, Hotkey},
};
use rune::{LoginItemStatus, TextEdit, Tx};
use rune_kit::{NumberFieldState, ShortcutRecorderState, shell::PaneState};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::{
    collections::{BTreeSet, HashMap},
    path::PathBuf,
    sync::Arc,
};

/// What the window asks the app to do. State changes at once; the engine's next snapshot corrects it.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Files that the person opened with this app.
    ImportSettings(Vec<PathBuf>),
    Enable(FeatureId, bool),
    SetOptions(FeatureId, Value),
    SetHotkey(FeatureId, Option<Hotkey>),
    AllowPermission(Permission),
    RefreshPermissions,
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
    /// Starts or stops the shortcut inspector. Findings arrive through [`State::set_inspection`].
    Inspect(bool),
    /// Shows what the inspector is doing already.
    FollowInspector,
    RevealApp(String),
    Copy(String),
}

/// What the shortcut inspector found for one key press.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Finding {
    pub combo: String,
    pub system: Vec<String>,
    pub apps: Vec<FoundApp>,
    pub front: Option<FoundApp>,
    /// Nitfix itself uses the combination.
    #[serde(default)]
    pub own: bool,
    #[serde(default)]
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FoundApp {
    pub name: String,
    pub bundle: String,
    pub path: String,
    /// `tap` for a process that sees every key, `likely` for one that reacted, `front` for the active one.
    pub evidence: String,
}

/// A feature's option, or with an empty key the feature's own hotkey.
pub type Slot = (FeatureId, String);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    General,
    Permissions,
    ShortcutInspector,
    Group(Group),
}

pub struct State {
    pub(super) features: Arc<Vec<FeatureState>>,
    pub(super) permissions: Vec<(Permission, bool)>,
    pub(super) login: LoginItemStatus,
    pub(super) page: Page,
    pub(super) search: TextEdit,
    pub(super) notice: Option<String>,
    pub(super) expanded: BTreeSet<FeatureId>,
    pub(super) texts: HashMap<Slot, TextEdit>,
    pub(super) numbers: HashMap<Slot, NumberFieldState>,
    pub(super) recorders: HashMap<Slot, ShortcutRecorderState>,
    pub(super) open_choice: Option<Slot>,
    pub(super) app_names: HashMap<String, String>,
    pub(super) sidebar: PaneState,
    pub(super) detecting: bool,
    pub(super) finding: Option<Finding>,
    send: Box<dyn Fn(Command)>,
}

impl State {
    pub fn new(send: impl Fn(Command) + 'static) -> Self {
        Self {
            features: Arc::default(),
            permissions: Vec::new(),
            login: LoginItemStatus::Disabled,
            page: Page::General,
            search: TextEdit::new(""),
            notice: None,
            expanded: BTreeSet::new(),
            texts: HashMap::new(),
            numbers: HashMap::new(),
            recorders: HashMap::new(),
            open_choice: None,
            app_names: HashMap::new(),
            sidebar: PaneState::new(216.0).range(190.0, 300.0),
            detecting: false,
            finding: None,
            send: Box::new(send),
        }
    }

    pub(super) fn send(&self, command: Command) {
        (self.send)(command);
    }

    pub fn feature(&self, id: FeatureId) -> Option<&FeatureState> {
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

    pub fn set_permissions(&mut self, permissions: Vec<(Permission, bool)>) {
        self.permissions = permissions;
    }

    pub fn set_login(&mut self, login: LoginItemStatus) {
        self.login = login;
    }

    pub fn set_notice(&mut self, notice: String) {
        self.notice = Some(notice);
    }

    pub(super) fn is_missing(&self, permission: Permission) -> bool {
        self.permissions.contains(&(permission, false))
    }

    /// Saves edits and stops listening for keys, because the page is going away.
    pub fn leave(&mut self) {
        self.commit_fields();
        if self.detecting {
            self.inspect(false);
        }
    }

    pub(super) fn inspect(&mut self, on: bool) {
        self.detecting = on;
        if on {
            self.finding = None;
        }
        self.send(Command::Inspect(on));
    }

    /// `finding` is the inspector's JSON, `null` before the first key press.
    pub fn set_inspection(&mut self, detecting: bool, finding: &str) {
        self.detecting = detecting;
        if let Ok(Some(finding)) = serde_json::from_str(finding) {
            self.finding = Some(finding);
        }
    }

    pub fn show(&mut self, page: Page) {
        self.leave();
        self.search = TextEdit::new("");
        self.open_choice = None;
        self.page = page;
        match page {
            Page::Permissions => self.send(Command::RefreshPermissions),
            Page::ShortcutInspector if self.is_enabled(FeatureId::ShortcutInspector) => {
                self.send(Command::FollowInspector)
            }
            _ => {}
        }
    }

    /// Rereads what can change in System Settings while the window is in the background.
    pub fn refresh(&self) {
        self.send(Command::RefreshPermissions);
    }

    pub fn show_window(&self) {
        self.send(Command::ShowWindow);
    }

    /// Handles `nitfix://permissions`, `nitfix://feature/<slug>`, and anything else as General.
    /// Links come from any web page, so they only navigate.
    pub fn open_url(&mut self, url: &str, tx: &mut Tx) {
        let target = url.split_once("://").map_or("", |(_, rest)| rest.trim_end_matches('/'));
        let feature = target.strip_prefix("feature/").and_then(FeatureId::from_slug);
        match feature {
            Some(id) => self.go_to(id, tx),
            None if target == "permissions" => self.show(Page::Permissions),
            None => self.show(Page::General),
        }
        self.send(Command::ShowWindow);
    }

    pub fn go_to(&mut self, id: FeatureId, tx: &mut Tx) {
        self.reveal(id);
        tx.scroll_into_view(id.slug());
    }

    pub(super) fn is_enabled(&self, id: FeatureId) -> bool {
        self.feature(id).is_some_and(|state| state.enabled)
    }

    pub fn open_files(&mut self, paths: &[PathBuf], _tx: &mut Tx) {
        self.send(Command::ImportSettings(paths.to_vec()));
    }

    /// Shows a feature on its own page with its options open.
    pub fn reveal(&mut self, id: FeatureId) {
        self.show(Page::Group(id.descriptor().group));
        self.expand(id, true);
    }

    pub fn search_for(&mut self, query: &str) {
        self.search = TextEdit::new(query);
    }

    pub(super) fn enable(&mut self, id: FeatureId, on: bool) {
        self.commit_fields();
        let Some(state) = self.feature_mut(id) else { return };
        state.enabled = on;
        state.problem = None;
        if !on {
            self.expanded.remove(&id);
        }
        self.send(Command::Enable(id, on));
    }

    pub(super) fn expand(&mut self, id: FeatureId, on: bool) {
        self.commit_fields();
        self.open_choice = None;
        if on && self.feature(id).is_some_and(has_options) {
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

    pub(super) fn set_hotkey(&mut self, slot: &Slot, hotkey: Option<Hotkey>) {
        if !slot.1.is_empty() {
            return self.set_option(slot, serde_json::json!(hotkey));
        }
        if let Some(state) = self.feature_mut(slot.0) {
            state.hotkey = hotkey;
            self.send(Command::SetHotkey(slot.0, hotkey));
        }
    }

    pub fn add_app(&mut self, slot: &Slot, bundle: String, name: String) {
        self.app_names.insert(bundle.clone(), name);
        self.add_item(slot, bundle);
    }

    /// Appends to a list option, or replaces a single one.
    pub(super) fn add_item(&mut self, slot: &Slot, item: String) {
        let Some(state) = self.feature(slot.0) else { return };
        let list = state
            .specs
            .iter()
            .any(|spec| spec.key == slot.1 && matches!(spec.control, Control::AppList | Control::FolderList));
        if !list {
            return self.set_option(slot, item.into());
        }
        let mut items = options::list(state, &slot.1);
        if !items.contains(&item) {
            items.push(item);
            self.set_option(slot, items.into());
        }
    }

    pub(super) fn remove_from_list(&mut self, slot: &Slot, item: &str) {
        let Some(state) = self.feature(slot.0) else { return };
        let mut items = options::list(state, &slot.1);
        items.retain(|kept| kept != item);
        self.set_option(slot, items.into());
    }

    pub fn name_apps(&mut self, names: Vec<(String, String)>) {
        self.app_names.extend(names);
    }

    /// Saves text and numbers still being typed. A field that leaves the window gets no blur event.
    pub fn commit_fields(&mut self) {
        let mut changed = Vec::new();
        for &id in &self.expanded {
            let Some(state) = self.feature(id) else { continue };
            for spec in &state.specs {
                let slot = (id, spec.key.clone());
                let value = match &spec.control {
                    Control::Text { default } => self
                        .texts
                        .get(&slot)
                        .filter(|edit| edit.text != options::text(state, &spec.key, default))
                        .map(|edit| Value::String(edit.text.clone())),
                    Control::Number { default, min, max, .. } => self
                        .numbers
                        .get(&slot)
                        .and_then(NumberFieldState::value)
                        .map(|value| value.clamp(*min, *max))
                        .filter(|value| *value != options::number(state, &spec.key, *default))
                        .map(options::number_value),
                    _ => None,
                };
                changed.extend(value.map(|value| (slot, value)));
            }
        }
        for (slot, value) in changed {
            self.set_option(&slot, value);
        }
    }

    /// Fills the field state behind an expanded feature, leaving a field in use alone.
    fn load_editors(&mut self, id: FeatureId) {
        let Ok(index) = self.features.binary_search_by_key(&id, |state| state.id) else { return };
        let features = Arc::clone(&self.features);
        let state = &features[index];
        let mut unnamed = Vec::new();
        if state.id.descriptor().kind == Kind::Action {
            self.load_recorder((id, String::new()), state.hotkey);
        }
        for spec in &state.specs {
            let slot = (id, spec.key.clone());
            match &spec.control {
                Control::Text { default } => {
                    let saved = options::text(state, &spec.key, default);
                    let edit = self.texts.entry(slot).or_insert_with(|| TextEdit::new(saved));
                    if !edit.focused && edit.text != saved {
                        *edit = TextEdit::new(saved);
                    }
                }
                Control::Number { default, .. } => {
                    let saved = options::number(state, &spec.key, *default);
                    let field = self.numbers.entry(slot).or_insert_with(|| NumberFieldState::new(Some(saved)));
                    if !field.is_focused() && field.value() != Some(saved) {
                        field.set_value(Some(saved));
                    }
                }
                Control::Hotkey => self.load_recorder(slot, options::hotkey(state, &spec.key)),
                Control::App => unnamed.extend(options::string(state, &spec.key).map(str::to_owned)),
                Control::AppList => unnamed.extend(options::list(state, &spec.key)),
                Control::Switch { .. } | Control::Choice { .. } | Control::Folder | Control::FolderList => {}
            }
        }
        unnamed.retain(|bundle| !self.app_names.contains_key(bundle));
        if !unnamed.is_empty() {
            self.send(Command::NameApps(unnamed));
        }
    }

    fn load_recorder(&mut self, slot: Slot, hotkey: Option<Hotkey>) {
        let saved = hotkey.and_then(crate::hotkey::to_shortcut);
        let recorder = self.recorders.entry(slot).or_default();
        if !recorder.is_recording() && recorder.shortcut() != saved.as_ref() {
            *recorder = ShortcutRecorderState::new(saved);
        }
    }

    pub(super) fn groups(&self) -> impl Iterator<Item = (Group, usize)> {
        names::GROUPS.into_iter().filter_map(|group| {
            let mut members = self.features.iter().filter(|state| state.id.descriptor().group == group).peekable();
            members.peek()?;
            Some((group, members.filter(|state| state.enabled).count()))
        })
    }
}

/// Actions always offer a hotkey.
pub(super) fn has_options(state: &FeatureState) -> bool {
    state.enabled && (!state.specs.is_empty() || state.id.descriptor().kind == Kind::Action)
}
