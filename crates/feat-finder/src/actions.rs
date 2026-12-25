//! Actions on the front Finder window. Their own shortcut works only in Finder, so a key such as
//! Control+A keeps its meaning in other apps.

use crate::{
    behavior::{KeyFilter, On, Rule, choices, give_back, spec},
    ctx::{COMMAND, Ctx, FINDER, Lane},
    preference::COLUMN_SIZING,
    remap::PLAIN,
    transfer::{Mac, Mode, transfer},
    view::{self, Focus},
};
use anyhow::{Result, bail};
use nitfix_core::{
    Feature, FeatureId, FilterSlot, Host, Invocation, Mods, Output, Signal,
    settings::{Control, Hotkey, OptionSpec},
};
use nitfix_platform::{apps, defaults::Domain, finder_events as events};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

const PLACES: &[Focus] = &[Focus::Files, Focus::Desktop];
const CONTROL: Mods = Mods { control: true, ..PLAIN };
const OPTION: Mods = Mods { option: true, ..PLAIN };
const OPTION_SHIFT: Mods = Mods { shift: true, ..OPTION };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    FitColumns,
    InvertSelection,
    Transfer(Mode),
}

impl Kind {
    fn default_shortcut(self) -> (On, Mods) {
        match self {
            Self::FitColumns => (On::Letter('a'), CONTROL),
            Self::InvertSelection => (On::Letter('i'), CONTROL),
            Self::Transfer(Mode::Move) => (On::Letter('m'), Mods { shift: true, ..COMMAND }),
            Self::Transfer(Mode::Copy) => (On::Letter('m'), Mods { shift: true, option: true, ..COMMAND }),
        }
    }

    /// Reads a menu choice such as `option-shift-i`, or a recorded shortcut. `None` turns it off.
    fn shortcut(self, options: &Value) -> Option<(On, Mods)> {
        let (on, mods) = self.default_shortcut();
        match options.get("shortcut") {
            Some(Value::String(choice)) => match choice.rsplit_once('-').map_or(choice.as_str(), |(mods, _)| mods) {
                "none" => None,
                "option" => Some((on, OPTION)),
                "option-shift" => Some((on, OPTION_SHIFT)),
                _ => Some((on, mods)),
            },
            Some(saved) => Some(
                serde_json::from_value::<Hotkey>(saved.clone()).map_or((on, mods), |new| (On::Key(new.key), new.mods)),
            ),
            None => Some((on, mods)),
        }
    }
}

pub struct Action {
    kind: Kind,
    ctx: Arc<Ctx>,
    lane: Option<Lane>,
}

impl Action {
    pub fn new(kind: Kind, ctx: &Arc<Ctx>) -> Self {
        Self { kind, ctx: ctx.clone(), lane: None }
    }

    fn go(&mut self, invocation: &Invocation) -> Result<()> {
        let id = self.id();
        let lane = self.lane.get_or_insert_with(|| Lane::new(id));
        match self.kind {
            Kind::FitColumns => {
                if Domain::app(FINDER).read(COLUMN_SIZING)? == Some(Value::Bool(true)) {
                    bail!("Finder already fits columns automatically");
                }
                // Fits every column to its own names, including the ones scrolled out of view.
                let handle = view::column_handle()?;
                lane.run(move || {
                    events::option_double_click(handle);
                    Ok(())
                });
            }
            Kind::InvertSelection => lane.run(view::invert_selection),
            Kind::Transfer(mode) => {
                let folder = invocation.args.get("destination").and_then(Value::as_str).map(PathBuf::from);
                if folder.as_deref().is_some_and(Path::is_relative) {
                    bail!("The destination needs a full path");
                }
                let (items, next) = (invocation.paths.clone(), lane.clone());
                lane.run(move || start_transfer(items, folder, mode, &next));
            }
        }
        Ok(())
    }
}

fn start_transfer(mut items: Vec<PathBuf>, folder: Option<PathBuf>, mode: Mode, lane: &Lane) -> Result<()> {
    if items.is_empty() {
        items = events::selection()?;
    }
    if items.is_empty() {
        bail!("Select something in Finder first");
    }
    if let Some(folder) = folder {
        return finish_transfer(&items, &folder, mode);
    }
    let what = match items.as_slice() {
        [one] => format!("“{}”", one.file_name().unwrap_or(one.as_os_str()).to_string_lossy()),
        many => format!("{} items", many.len()),
    };
    let button = if mode == Mode::Move { "Move" } else { "Copy" };
    let lane = lane.clone();
    events::pick_folder(&format!("{button} {what} to"), button, move |folder| {
        lane.run(move || {
            events::activate()?;
            folder.map_or(Ok(()), |folder| finish_transfer(&items, &folder, mode))
        });
    });
    Ok(())
}

fn finish_transfer(items: &[PathBuf], folder: &Path, mode: Mode) -> Result<()> {
    let report = transfer(&Mac, items, folder, mode);
    if report.failed.is_empty() {
        return Ok(());
    }
    let title = if mode == Mode::Move { "Some items were not moved" } else { "Some items were not copied" };
    let mut lines: Vec<_> = report.failed.iter().take(5).cloned().collect();
    if report.failed.len() > lines.len() {
        lines.push(format!("{} more", report.failed.len() - lines.len()));
    }
    events::notice(title, &lines.join("\n"));
    bail!("{} of {} items failed", report.failed.len(), items.len());
}

impl Feature for Action {
    fn id(&self) -> FeatureId {
        match self.kind {
            Kind::FitColumns => FeatureId::FitColumnsNow,
            Kind::InvertSelection => FeatureId::InvertFinderSelection,
            Kind::Transfer(Mode::Move) => FeatureId::MoveSelectionTo,
            Kind::Transfer(Mode::Copy) => FeatureId::CopySelectionTo,
        }
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        let id = self.id();
        self.ctx.acquire(id)?;
        if let Some((on, mods)) = self.kind.shortcut(&host.options(id)) {
            let rules = vec![Rule { on, mods, name: "go", places: PLACES }];
            host.add_filter(id, FilterSlot::Normal, Box::new(KeyFilter::new(&self.ctx, rules, host.poster(id))));
        }
        Ok(())
    }

    fn disable(&mut self, host: &dyn Host) -> Result<()> {
        host.remove_filters(self.id());
        self.ctx.release(self.id());
        // A running transfer keeps its own handle and finishes.
        self.lane = None;
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, _host: &dyn Host) -> Result<()> {
        self.ctx.on_signal(signal);
        let Signal::Custom { data, .. } = signal else { return Ok(()) };
        if !self.ctx.live(PLACES) {
            return give_back(data);
        }
        self.go(&Invocation::default())
    }

    fn run(&mut self, invocation: &Invocation, _host: &dyn Host) -> Result<Output> {
        // A system-wide hotkey carries no arguments, and must not change a window nobody looks at.
        let from_hotkey = invocation.args.is_null() && invocation.paths.is_empty();
        if from_hotkey && apps::frontmost().is_none_or(|app| app.bundle != FINDER) {
            bail!("Switch to Finder first");
        }
        self.go(invocation)?;
        Ok(Output::default())
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        let choice = |letter: &str| {
            let ids = ["control", "option", "option-shift"].map(|mods| format!("{mods}-{letter}"));
            let upper = letter.to_uppercase();
            let labels = ["Control", "Option", "Option+Shift"].map(|mods| format!("{mods}+{upper}"));
            let mut all: Vec<_> = ids.iter().zip(&labels).map(|(id, label)| (id.as_str(), label.as_str())).collect();
            all.push(("none", "None"));
            choices(&ids[0], &all)
        };
        let (label, control) = match self.kind {
            Kind::FitColumns => ("Shortcut in Finder", choice("a")),
            Kind::InvertSelection => ("Shortcut in Finder", choice("i")),
            Kind::Transfer(Mode::Move) => ("Shortcut in Finder (Shift+Command+M when empty)", Control::Hotkey),
            Kind::Transfer(Mode::Copy) => ("Shortcut in Finder (Option+Shift+Command+M when empty)", Control::Hotkey),
        };
        vec![spec("shortcut", label, control)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nitfix_core::Key;
    use serde_json::json;

    #[test]
    fn every_offered_choice_gives_its_own_shortcut() {
        let read = |kind: Kind, value: Value| kind.shortcut(&json!({ "shortcut": value }));
        assert_eq!(read(Kind::InvertSelection, json!("control-i")), Some((On::Letter('i'), CONTROL)));
        assert_eq!(read(Kind::InvertSelection, json!("option-i")), Some((On::Letter('i'), OPTION)));
        assert_eq!(read(Kind::InvertSelection, json!("option-shift-i")), Some((On::Letter('i'), OPTION_SHIFT)));
        assert_eq!(read(Kind::FitColumns, json!("none")), None);
        assert_eq!(Kind::FitColumns.shortcut(&Value::Null), Some((On::Letter('a'), CONTROL)));
        let recorded = Hotkey { key: Key(40), mods: CONTROL };
        assert_eq!(read(Kind::Transfer(Mode::Move), json!(recorded)), Some((On::Key(Key(40)), CONTROL)));
        assert_eq!(read(Kind::Transfer(Mode::Copy), Value::Null), Some(Kind::Transfer(Mode::Copy).default_shortcut()));
    }
}
