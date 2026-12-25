//! Small pieces of system interface: the alert sound, questions, and buttons in System Settings.

use crate::ax::{self, Element};
use anyhow::{Result, bail};
use objc2_app_kit::NSBeep;
use objc2_core_foundation::{CFString, CFUserNotification};
use objc2_core_graphics::{CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventType};

const RECENT_CLICK: f64 = 1.0;
/// Bounds a walk through a window whose tree is larger than expected.
const MAX_ELEMENTS: usize = 4000;

pub fn beep() {
    NSBeep();
}

/// Whether a click made with Option held led here, as opposed to a keyboard shortcut.
pub fn option_clicked() -> bool {
    let state = CGEventSourceStateID::CombinedSessionState;
    let click = CGEventSource::seconds_since_last_event_type(state, CGEventType::LeftMouseUp);
    let key = CGEventSource::seconds_since_last_event_type(state, CGEventType::KeyDown);
    CGEventSource::flags_state(state).contains(CGEventFlags::MaskAlternate) && click < RECENT_CLICK && click < key
}

/// Asks a question above all windows and waits for the answer, so call it from a worker thread.
/// Returns whether the user chose `accept`.
pub fn ask(title: &str, message: &str, accept: &str, decline: &str) -> Result<bool> {
    let [title, message, accept, decline] = [title, message, accept, decline].map(CFString::from_str);
    let mut answer = 0;
    let status = unsafe {
        CFUserNotification::display_alert(
            0.0,
            1, // Note level: no warning icon.
            None,
            None,
            None,
            Some(&title),
            Some(&message),
            Some(&accept),
            Some(&decline),
            None,
            &mut answer,
        )
    };
    if status != 0 {
        bail!("The question could not be shown ({status})");
    }
    Ok(answer & 3 == 0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Button,
    Switch,
}

/// The first button or switch labelled with one of `titles` in the app's windows.
pub fn find_control(pid: i32, control: Control, titles: &[String]) -> ax::Result<Option<Element>> {
    let mut queue = Element::app(pid).windows()?;
    let mut seen = 0;
    while let Some(element) = queue.pop() {
        seen += 1;
        if seen > MAX_ELEMENTS {
            break;
        }
        let role = element.string("AXRole").unwrap_or_default();
        let wanted = match control {
            Control::Button => role == "AXButton",
            Control::Switch => matches!(role.as_str(), "AXCheckBox" | "AXSwitch"),
        };
        if wanted
            && labels(&element, control)
                .iter()
                .any(|label| titles.iter().any(|title| label.starts_with(title.as_str())))
        {
            return Ok(Some(element));
        }
        if let Ok(children) = element.elements("AXChildren") {
            queue.extend(children.into_iter().rev());
        }
    }
    Ok(None)
}

fn labels(element: &Element, control: Control) -> Vec<String> {
    let mut labels: Vec<_> = ["AXTitle", "AXDescription"].iter().filter_map(|name| element.string(name).ok()).collect();
    if let Ok(title) = element.element("AXTitleUIElement") {
        labels.extend(title.string("AXValue"));
    }
    if control == Control::Button {
        // SwiftUI rows keep their text in child elements.
        let children = element.elements("AXChildren").unwrap_or_default();
        labels.extend(children.iter().filter_map(|child| child.string("AXValue").ok()));
    }
    labels
}

/// Whether a dialog covers one of the app's windows.
pub fn has_sheet(pid: i32) -> bool {
    let windows = Element::app(pid).windows().unwrap_or_default();
    windows.iter().any(|window| {
        window
            .elements("AXChildren")
            .unwrap_or_default()
            .iter()
            .any(|child| child.string("AXRole").is_ok_and(|role| role == "AXSheet"))
    })
}
