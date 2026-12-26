//! Opens each new screenshot from its floating thumbnail and shows the markup tools.

use super::{Prefs, domain};
use crate::media::state::{Setting, StateFile};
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

const UI: &str = "com.apple.screencaptureui";
const UI_PROCESS: &str = "screencaptureui";
const LABELS: &str =
    "/System/Library/CoreServices/screencaptureui.app/Contents/Resources/ScreenshotAnnotationWindowController.loctable";
const LABEL_KEY: &str = "KqC-Fi-bPq.ibExternalAccessibilityDescription";
const IDLE: Duration = Duration::from_millis(700);
const BUSY: Duration = Duration::from_millis(250);
const DEPTH: u8 = 10;
const ELEMENTS: usize = 400;

#[derive(Default)]
pub struct Preview {
    alive: Option<Arc<AtomicBool>>,
}

impl Preview {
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
        FeatureId::ScreenshotAutoPreview
    }

    fn enable(&mut self, _: &dyn Host) -> Result<()> {
        self.stop();
        if domain().read("show-thumbnail")? == Some(Value::Bool(false)) {
            thumbnail().change(&json!(true))?;
            defaults::restart(UI_PROCESS);
        }
        let alive = Arc::new(AtomicBool::new(true));
        self.alive = Some(alive.clone());
        std::thread::Builder::new().name("nitfix-preview".into()).spawn(move || serve(&alive))?;
        Ok(())
    }

    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        self.stop();
        if thumbnail().restore()? {
            defaults::restart(UI_PROCESS);
        }
        Ok(())
    }
}

fn serve(alive: &AtomicBool) {
    let labels = labels();
    // Windows that were dealt with, until they close.
    let (mut opened, mut marked) = (Vec::new(), Vec::new());
    while alive.load(Ordering::Acquire) {
        // The tool only runs around a screenshot, and macOS does not announce its launch.
        let Some(app) = apps::find(UI).into_iter().next() else {
            opened.clear();
            marked.clear();
            std::thread::sleep(IDLE);
            continue;
        };
        let windows = windows(&Element::app(app.pid));
        opened.retain(|known| windows.contains(known));
        marked.retain(|known| windows.contains(known));
        for window in windows {
            if marked.contains(&window) {
                continue;
            }
            let buttons = buttons(&window);
            // The thumbnail is one single button. The capture toolbar and the preview have many.
            let (button, done) = if let [(button, _)] = buttons.as_slice() {
                // The preview shows Done alone for a moment while it opens. The thumbnail is all button.
                let frame = window.frame().ok();
                let is_thumbnail = frame.is_some() && frame == button.frame().ok();
                if !is_thumbnail || opened.contains(&window) || !Prefs::read().to_folder {
                    continue;
                }
                (button, &mut opened)
            } else {
                let names = buttons.iter().map(|(_, names)| names.as_slice());
                let Some(at) = markup(names, &labels) else { continue };
                (&buttons[at].0, &mut marked)
            };
            match button.perform("AXPress") {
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

/// The button that shows the markup tools.
fn markup<'a>(mut buttons: impl Iterator<Item = &'a [String]>, labels: &HashSet<String>) -> Option<usize> {
    buttons.position(|names| names.iter().any(|name| labels.contains(name)))
}

/// The name of the markup button in every language of macOS, in lower case.
fn labels() -> HashSet<String> {
    let table = process::run("/usr/bin/plutil", &["-convert", "json", "-o", "-", LABELS], Duration::from_secs(10))
        .and_then(|text| Ok(serde_json::from_str(&text)?))
        .inspect_err(|error| log::error(format_args!("screenshot labels: {error:#}")))
        .unwrap_or_default();
    collect(&table, LABEL_KEY).chain(["markup".to_owned()]).collect()
}

/// Values of a key in a `loctable`, which maps each language to its texts.
fn collect(table: &Value, key: &str) -> impl Iterator<Item = String> {
    let languages = table.as_object().into_iter().flat_map(|table| table.values());
    languages.filter_map(move |texts| Some(texts.get(key)?.as_str()?.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_is_found_by_its_name_in_the_system_language() {
        let labels = collect(&json!({"de": {"k": "Markieren", "x": "Löschen"}, "LocProvenance": 1}), "k").collect();
        let pick = |buttons: &[&str]| {
            let names: Vec<_> = buttons.iter().map(|name| vec![(*name).to_owned()]).collect();
            markup(names.iter().map(Vec::as_slice), &labels)
        };
        assert_eq!(pick(&["löschen", "markieren", "fertig"]), Some(1));
        assert_eq!(pick(&["löschen", "fertig"]), None);
    }
}
