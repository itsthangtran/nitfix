//! One operation offered as a Finder item, a service, or both.

use crate::{extensions, jobs, tickets};
use anyhow::{Result, bail};
use nitfix_core::{
    Feature, FeatureId, Host, Invocation, Kind, Output, Signal,
    ipc::MenuEntry,
    settings::{Control, OptionSpec},
};
use nitfix_platform::{file_meta, finder};
use serde_json::Value;
use std::{
    fs::{self, Metadata},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

/// Menu facts are only read for this many items.
const FACT_LIMIT: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    File,
    Folder,
    /// A folder that Finder shows as one file.
    Package,
    Symlink,
    Other,
}

#[derive(Clone, Debug)]
pub struct Fact {
    pub path: PathBuf,
    pub form: Form,
    pub metadata: Metadata,
    /// Lowercase, empty when there is none.
    pub extension: String,
}

pub fn extension(path: &Path) -> String {
    path.extension().map(|extension| extension.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn form(path: &Path, metadata: &Metadata) -> Form {
    let kind = metadata.file_type();
    if kind.is_symlink() {
        Form::Symlink
    } else if kind.is_dir() {
        // Every package has an extension, which saves asking the system about ordinary folders.
        if path.extension().is_some() && file_meta::is_package(path) { Form::Package } else { Form::Folder }
    } else if kind.is_file() {
        Form::File
    } else {
        Form::Other
    }
}

impl Fact {
    fn read(path: &Path) -> Option<Self> {
        let metadata = fs::symlink_metadata(path).ok()?;
        Some(Self { path: path.to_owned(), form: form(path, &metadata), extension: extension(path), metadata })
    }

    pub fn is_app(&self) -> bool {
        self.form == Form::Package && self.extension == "app"
    }
}

/// Every item of one menu asks about the same files, so the last answer is kept briefly.
fn facts(paths: &[PathBuf]) -> Arc<Vec<Fact>> {
    static LAST: Mutex<Option<(Instant, Arc<Vec<Fact>>)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    let count = paths.len().min(FACT_LIMIT);
    if let Some((at, facts)) = &*last
        && at.elapsed() < Duration::from_millis(500)
        && facts.len() == count
        && facts.iter().map(|fact| &fact.path).eq(&paths[..count])
    {
        return facts.clone();
    }
    let facts = Arc::new(paths[..count].iter().filter_map(|path| Fact::read(path)).collect());
    *last = Some((Instant::now(), Arc::clone(&facts)));
    facts
}

/// What a menu is shown for.
pub struct Look<'a> {
    pub id: FeatureId,
    pub paths: &'a [PathBuf],
    pub container: Option<&'a Path>,
    pub options: &'a Value,
    pub facts: Arc<Vec<Fact>>,
}

impl Look<'_> {
    pub fn one(&self) -> Option<&Fact> {
        match &**self.facts {
            [fact] if self.paths.len() == 1 => Some(fact),
            _ => None,
        }
    }

    pub fn has_items(&self) -> bool {
        !self.facts.is_empty()
    }

    pub fn all(&self, test: impl Fn(&Fact) -> bool) -> bool {
        self.has_items() && self.facts.len() == self.paths.len().min(FACT_LIMIT) && self.facts.iter().all(test)
    }

    /// The folder clicked on its empty area, or the one selected folder.
    pub fn folder(&self) -> Option<&Path> {
        self.container.or_else(|| self.one().filter(|fact| fact.form == Form::Folder).map(|fact| &*fact.path))
    }

    /// The folder the user is looking at.
    pub fn place(&self) -> Option<&Path> {
        self.container.or_else(|| self.paths.first()?.parent())
    }

    pub fn row(&self, title: impl Into<String>, symbol: &str) -> MenuEntry {
        MenuEntry {
            id: self.id,
            title: title.into(),
            arg: Value::Null,
            symbol: Some(symbol.into()),
            children: Vec::new(),
        }
    }

    /// The item as the catalog names it.
    pub fn entry(&self, symbol: &str) -> MenuEntry {
        self.row(self.id.descriptor().title, symbol)
    }

    pub fn entry_if(&self, shown: bool, symbol: &str) -> Vec<MenuEntry> {
        if shown { vec![self.entry(symbol)] } else { Vec::new() }
    }

    /// Hidden without rows, because an empty submenu would be a dead item.
    pub fn submenu(&self, symbol: &str, children: Vec<MenuEntry>) -> Vec<MenuEntry> {
        if children.is_empty() { Vec::new() } else { vec![MenuEntry { children, ..self.entry(symbol) }] }
    }
}

pub fn with_arg(mut entry: MenuEntry, arg: Value) -> MenuEntry {
    entry.arg = arg;
    entry
}

/// One run, on a worker thread.
#[derive(Clone, Debug)]
pub struct Task {
    pub id: FeatureId,
    pub paths: Vec<PathBuf>,
    pub container: Option<PathBuf>,
    pub text: Option<String>,
    pub args: Value,
    pub options: Value,
    /// Options of `screenshot-ai-naming`, which every AI rename follows.
    pub naming: Value,
}

impl Task {
    pub fn arg(&self, key: &str) -> Option<&str> {
        self.args.get(key).and_then(Value::as_str)
    }

    pub fn items(&self) -> Result<&[PathBuf]> {
        if self.paths.is_empty() { bail!("Select something in Finder first") } else { Ok(&self.paths) }
    }

    pub fn folder(&self) -> Result<PathBuf> {
        if let Some(container) = &self.container {
            return Ok(container.clone());
        }
        match &self.paths[..] {
            [path] if path.is_dir() => Ok(path.clone()),
            _ => bail!("Select one folder first"),
        }
    }

    pub fn place(&self) -> Result<PathBuf> {
        let parent = || self.paths.first().and_then(|path| path.parent()).map(Path::to_owned);
        match self.container.clone().or_else(parent) {
            Some(place) => Ok(place),
            None => Ok(finder::target_folder()?),
        }
    }

    /// Fills in the Finder selection for a run from a keyboard shortcut, which brings no files.
    /// An action in the Shortcuts app names its files itself, so there an empty list is a mistake
    /// and must not change whatever happens to be selected.
    fn complete(&mut self) -> Result<()> {
        if self.paths.is_empty() && self.container.is_none() {
            if self.args.get("ticket").is_some() {
                bail!("The action got no files");
            }
            self.paths = finder::selection()?;
            if self.paths.is_empty() {
                self.container = Some(finder::target_folder()?);
            }
        }
        Ok(())
    }
}

/// Call it when option choices have changed.
pub type Refresh = Box<dyn Fn() + Send>;

#[derive(Clone, Copy)]
pub struct Spec {
    pub menu: fn(&Look) -> Vec<MenuEntry>,
    pub run: fn(&Task) -> Result<Output>,
    pub options: fn(&Value) -> Vec<OptionSpec>,
    pub start: fn(&Value, Refresh),
    /// Works on files, so a run without any uses the Finder selection.
    pub files: bool,
}

impl Spec {
    pub const fn new(run: fn(&Task) -> Result<Output>) -> Self {
        Self { menu: |_| Vec::new(), run, options: |_| Vec::new(), start: |_, _| {}, files: true }
    }

    pub const fn menu(self, menu: fn(&Look) -> Vec<MenuEntry>) -> Self {
        Self { menu, ..self }
    }

    pub const fn options(self, options: fn(&Value) -> Vec<OptionSpec>) -> Self {
        Self { options, ..self }
    }

    pub const fn start(self, start: fn(&Value, Refresh)) -> Self {
        Self { start, ..self }
    }

    pub const fn without_files(self) -> Self {
        Self { files: false, ..self }
    }

    pub fn feature(self, id: FeatureId) -> Box<dyn Feature> {
        Box::new(Tool { id, spec: self, options: Value::Null })
    }
}

const REFRESH: &str = "refresh";

struct Tool {
    id: FeatureId,
    spec: Spec,
    /// As of the last `enable`, for option controls that depend on other options.
    options: Value,
}

impl Feature for Tool {
    fn id(&self) -> FeatureId {
        self.id
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        if self.id.descriptor().kind == Kind::FinderItem {
            extensions::use_finder_menu()?;
        }
        self.options = host.options(self.id);
        let post = host.poster(self.id);
        (self.spec.start)(&self.options, Box::new(move || post(REFRESH, Value::Null)));
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        if matches!(signal, Signal::Custom { name: REFRESH, .. }) {
            // Saving the same options publishes a new snapshot with the new choices.
            host.set_options(self.id, host.options(self.id));
        }
        Ok(())
    }

    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        if let Some(answer) = tickets::poll(&invocation.args) {
            return answer;
        }
        let mut task = Task {
            id: self.id,
            paths: invocation.paths.clone(),
            container: invocation.container.clone(),
            text: invocation.text.clone(),
            args: invocation.args.clone(),
            options: host.options(self.id),
            naming: host.options(FeatureId::ScreenshotAiNaming),
        };
        let spec = self.spec;
        jobs::run(self.id.descriptor().title, &invocation.args, move || {
            if spec.files {
                task.complete()?;
            }
            (spec.run)(&task)
        })
    }

    fn finder_entries(&mut self, invocation: &Invocation, host: &dyn Host) -> Vec<MenuEntry> {
        if self.id.descriptor().kind != Kind::FinderItem {
            return Vec::new();
        }
        let look = Look {
            id: self.id,
            paths: &invocation.paths,
            container: invocation.container.as_deref().filter(|_| invocation.paths.is_empty()),
            options: &host.options(self.id),
            facts: facts(&invocation.paths),
        };
        (self.spec.menu)(&look)
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        (self.spec.options)(&self.options)
    }
}

pub fn switch(key: &str, label: &str, default: bool) -> OptionSpec {
    option(key, label, Control::Switch { default })
}

pub fn option(key: &str, label: &str, control: Control) -> OptionSpec {
    OptionSpec { key: key.into(), label: label.into(), control }
}

pub fn flag(options: &Value, key: &str, default: bool) -> bool {
    options.get(key).and_then(Value::as_bool).unwrap_or(default)
}

/// `None` also for an empty text, which the settings window saves for a cleared field.
pub fn text<'a>(options: &'a Value, key: &str) -> Option<&'a str> {
    options.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty())
}

pub fn number(options: &Value, key: &str, default: f64) -> f64 {
    options.get(key).and_then(Value::as_f64).unwrap_or(default)
}

/// `None` when the option was never set.
pub fn list(options: &Value, key: &str) -> Option<Vec<String>> {
    let items = options.get(key)?.as_array()?;
    Some(items.iter().filter_map(Value::as_str).map(str::to_owned).collect())
}

pub fn name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

/// `"1 item"` or `"3 items"`.
pub fn count(count: usize, one: &str) -> String {
    if count == 1 { format!("1 {one}") } else { format!("{count} {one}s") }
}

pub fn said(text: impl Into<String>) -> Output {
    Output { text: Some(text.into()), paths: Vec::new() }
}

pub fn made(paths: Vec<PathBuf>) -> Output {
    Output { text: None, paths }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_shortcut_without_files_never_uses_the_finder_selection() {
        for id in [FeatureId::ServiceRenameWithAi, FeatureId::FinderMenuFolderColor] {
            let mut task = Task {
                id,
                paths: Vec::new(),
                container: None,
                text: None,
                args: json!({ "ticket": "a" }),
                options: Value::Null,
                naming: Value::Null,
            };
            assert_eq!(task.complete().unwrap_err().to_string(), "The action got no files");
            assert!(task.paths.is_empty() && task.container.is_none());

            task.paths = vec!["/tmp/a.png".into()];
            assert!(task.complete().is_ok());
        }
    }
}
