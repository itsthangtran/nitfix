//! Works the floating thumbnail and the preview window of the system screenshot tool.

use super::{Prefs, UI, UI_PROCESS, domain};
use crate::state::{Setting, StateFile};
use anyhow::Result;
use nitfix_core::{Feature, FeatureId, Host};
use nitfix_platform::{apps, ax::Element, defaults, log, process};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const LABELS: &str =
    "/System/Library/CoreServices/screencaptureui.app/Contents/Resources/ScreenshotAnnotationWindowController.loctable";
const LABEL_KEY: &str = "KqC-Fi-bPq.ibExternalAccessibilityDescription";
const IDLE: Duration = Duration::from_millis(700);
const BUSY: Duration = Duration::from_millis(250);
const DEPTH: u8 = 10;
const ELEMENTS: usize = 400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    MarkupTools,
    OpenPreview,
}

pub struct Preview {
    aim: Aim,
    alive: Option<Arc<AtomicBool>>,
}

impl Preview {
    pub fn new(aim: Aim) -> Self {
        Self { aim, alive: None }
    }

    fn stop(&mut self) {
        if let Some(alive) = self.alive.take() {
            alive.store(false, Ordering::Release);
        }
    }
}

/// The preview opens from the thumbnail, so the thumbnail must be on.
fn thumbnail() -> Setting {
    Setting { domain: domain(), key: "show-thumbnail", saved: StateFile::new("screenshot-auto-preview") }
}

impl Feature for Preview {
    fn id(&self) -> FeatureId {
        match self.aim {
            Aim::MarkupTools => FeatureId::ScreenshotMarkupTools,
            Aim::OpenPreview => FeatureId::ScreenshotAutoPreview,
        }
    }

    fn enable(&mut self, _: &dyn Host) -> Result<()> {
        self.stop();
        if self.aim == Aim::OpenPreview && domain().read("show-thumbnail")? == Some(Value::Bool(false)) {
            thumbnail().change(&json!(true))?;
            defaults::restart(UI_PROCESS);
        }
        let (aim, alive) = (self.aim, Arc::new(AtomicBool::new(true)));
        self.alive = Some(alive.clone());
        std::thread::Builder::new().name("nitfix-preview".into()).spawn(move || serve(aim, &alive))?;
        Ok(())
    }

    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        self.stop();
        if self.aim == Aim::OpenPreview && thumbnail().restore()? {
            defaults::restart(UI_PROCESS);
        }
        Ok(())
    }
}

fn serve(aim: Aim, alive: &AtomicBool) {
    let labels = if aim == Aim::MarkupTools { labels() } else { HashSet::new() };
    // Windows that were dealt with, until they close.
    let mut done: Vec<Element> = Vec::new();
    while alive.load(Ordering::Acquire) {
        // The tool only runs around a screenshot, and macOS does not announce its launch.
        let Some(app) = apps::find(UI).into_iter().next() else {
            done.clear();
            std::thread::sleep(IDLE);
            continue;
        };
        let windows = windows(&Element::app(app.pid));
        done.retain(|known| windows.contains(known));
        for window in windows {
            if done.contains(&window) {
                continue;
            }
            let buttons = buttons(&window);
            let names: Vec<_> = buttons.iter().map(|(_, names)| names.as_slice()).collect();
            let Some(chosen) = choose(aim, &names, &labels) else { continue };
            // The preview shows Done alone for a moment while it opens. The thumbnail is all button.
            let frames = (window.frame().ok(), buttons[chosen].0.frame().ok());
            if aim == Aim::OpenPreview && (frames.0.is_none() || frames.0 != frames.1) {
                continue;
            }
            if aim == Aim::OpenPreview && !Prefs::read().to_folder {
                continue;
            }
            match buttons[chosen].0.perform("AXPress") {
                Ok(()) => done.push(window),
                Err(error) => log::error(format_args!("the screenshot preview did not react: {error}")),
            }
        }
        std::thread::sleep(BUSY);
    }
}

fn windows(app: &Element) -> Vec<Element> {
    let mut windows = app.windows().unwrap_or_default();
    // The thumbnail is a panel that is not always listed as a window.
    for child in app.elements("AXChildren").unwrap_or_default() {
        let bar = child.string("AXRole").is_ok_and(|role| role.starts_with("AXMenu"));
        if !bar && !windows.contains(&child) {
            windows.push(child);
        }
    }
    windows
}

type Button = (Element, Vec<String>);

/// Everything in a window that can be pressed, with its names in lower case.
fn buttons(window: &Element) -> Vec<Button> {
    let mut found = Vec::new();
    let mut open = vec![(window.clone(), 0)];
    let mut left = ELEMENTS;
    while let Some((element, depth)) = open.pop() {
        if left == 0 {
            break;
        }
        left -= 1;
        // The window itself lists AXRaise only; the thumbnail view answers AXPress.
        if element.actions().is_ok_and(|actions| actions.iter().any(|action| action == "AXPress")) {
            let names = ["AXDescription", "AXTitle", "AXHelp"].into_iter().filter_map(|name| element.string(name).ok());
            found.push((element.clone(), names.map(|name| name.to_lowercase()).collect()));
        }
        if depth < DEPTH {
            open.extend(element.elements("AXChildren").unwrap_or_default().into_iter().map(|child| (child, depth + 1)));
        }
    }
    found
}

/// The button to press in a window, if this is the window that is waited for.
fn choose(aim: Aim, buttons: &[&[String]], labels: &HashSet<String>) -> Option<usize> {
    match aim {
        // The thumbnail is one single button. The capture toolbar and the preview have many.
        Aim::OpenPreview => (buttons.len() == 1).then_some(0),
        Aim::MarkupTools => {
            let named = |names: &&[String]| names.iter().any(|name| labels.contains(name));
            (buttons.len() > 1).then(|| buttons.iter().position(named)).flatten()
        }
    }
}

/// The name of the markup button in every language of macOS, in lower case.
fn labels() -> HashSet<String> {
    let table = process::run("/usr/bin/plutil", &["-convert", "json", "-o", "-", LABELS], Duration::from_secs(10))
        .and_then(|text| Ok(serde_json::from_str(&text)?))
        .inspect_err(|error| log::error(format_args!("screenshot labels: {error:#}")))
        .unwrap_or_default();
    collect(&table, &[LABEL_KEY]).into_iter().chain(["markup".to_owned()]).collect()
}

/// Values of some keys in a `loctable`, which maps each language to its texts.
pub fn collect(table: &Value, keys: &[&str]) -> HashSet<String> {
    let languages = table.as_object().into_iter().flat_map(|table| table.values());
    languages.flat_map(|texts| keys.iter().filter_map(|key| texts.get(*key)?.as_str())).map(str::to_lowercase).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(aim: Aim, buttons: &[&str]) -> Option<usize> {
        let labels = collect(&json!({"de": {"k": "Markieren", "x": "Löschen"}, "LocProvenance": 1}), &["k"]);
        let names: Vec<_> = buttons.iter().map(|name| vec![(*name).to_owned()]).collect();
        choose(aim, &names.iter().map(Vec::as_slice).collect::<Vec<_>>(), &labels)
    }

    #[test]
    fn only_the_thumbnail_is_opened() {
        assert_eq!(pick(Aim::OpenPreview, &["bild"]), Some(0));
        assert_eq!(pick(Aim::OpenPreview, &[]), None);
        assert_eq!(pick(Aim::OpenPreview, &["schließen", "aufnehmen"]), None);
    }

    #[test]
    fn markup_is_found_by_its_name_in_the_system_language() {
        assert_eq!(pick(Aim::MarkupTools, &["löschen", "markieren", "fertig"]), Some(1));
        assert_eq!(pick(Aim::MarkupTools, &["löschen", "fertig"]), None);
        assert_eq!(pick(Aim::MarkupTools, &["markieren"]), None);
    }
}
