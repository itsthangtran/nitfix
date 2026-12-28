//! Reads Finder's windows through Accessibility. Identifiers such as `FinderWindow` and
//! `ListView` are the same in every language; titles and descriptions are not.

use crate::finder::ctx::FINDER;
use nitfix_platform::{
    apps,
    ax::{Element, Error},
    windows,
};
use std::time::Duration;

const FILE_VIEWS: [&str; 4] = ["ListView", "IconView", "ColumnView", "GalleryView"];
const TEXT_ROLES: [&str; 4] = ["AXTextField", "AXTextArea", "AXComboBox", "AXSearchField"];
/// Panels that take the keyboard while Finder stays the active app.
const LAUNCHERS: [&str; 7] =
    ["Spotlight", "Siri", "Raycast", "Alfred", "LaunchBar", "UserNotificationCenter", "SecurityAgent"];

/// What the keyboard acts on in Finder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Focus {
    /// Not read yet, or Finder did not answer.
    #[default]
    Unknown,
    /// The files in a window or on the desktop.
    Files,
    /// Another part of a Finder window, such as the sidebar.
    Window,
    /// Renaming, searching or typing in any other field.
    Text,
    /// Quick Look, dialogs, Get Info and other windows.
    Other,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Node {
    role: String,
    subrole: String,
    id: String,
}

impl Node {
    fn read(element: &Element) -> Self {
        let text = |name| element.string(name).unwrap_or_default();
        Self { role: text("AXRole"), subrole: text("AXSubrole"), id: text("AXIdentifier") }
    }
}

fn finder() -> Option<Element> {
    apps::find(FINDER).first().map(|app| Element::app(app.pid).with_timeout(Duration::from_millis(250)))
}

/// From the element up to its window or app.
fn chain(element: Element) -> Vec<Node> {
    let mut nodes = Vec::new();
    let mut next = Some(element);
    while let Some(element) = next.take().filter(|_| nodes.len() < 16) {
        let node = Node::read(&element);
        if node.role != "AXWindow" && node.role != "AXApplication" {
            next = element.element("AXParent").ok();
        }
        nodes.push(node);
    }
    nodes
}

fn classify(nodes: &[Node]) -> Focus {
    let Some(first) = nodes.first() else { return Focus::Unknown };
    let window = nodes.iter().find(|node| node.role == "AXWindow");
    if window.is_some_and(|window| window.subrole == "Quick Look") {
        return Focus::Other;
    }
    if TEXT_ROLES.contains(&first.role.as_str()) {
        return Focus::Text;
    }
    if nodes.iter().any(|node| matches!(node.role.as_str(), "AXMenu" | "AXMenuBar" | "AXSheet" | "AXPopover")) {
        return Focus::Other;
    }
    match window {
        // Desktop icons live in a scroll area directly under the app.
        None if first.role != "AXApplication" && nodes.last().is_some_and(|node| node.role == "AXApplication") => {
            Focus::Files
        }
        None => Focus::Unknown,
        Some(window) if window.id != "FinderWindow" => Focus::Other,
        Some(_) if nodes.iter().any(|node| FILE_VIEWS.contains(&node.id.as_str())) => Focus::Files,
        Some(_) => Focus::Window,
    }
}

pub fn focus() -> Focus {
    let Some(app) = finder() else { return Focus::Unknown };
    match app.element("AXFocusedUIElement") {
        Ok(element) => classify(&chain(element)),
        // With every window closed the desktop has the keyboard but reports no element.
        Err(Error::NoValue) if matches!(app.focused_window(), Err(Error::NoValue)) => Focus::Files,
        Err(_) => Focus::Unknown,
    }
}

/// True when Finder says that no file is selected where the keyboard is. False also when it does not answer.
pub fn nothing_selected() -> bool {
    let focused = finder().and_then(|app| app.element("AXFocusedUIElement").ok());
    // A list has rows. The other views and the desktop have children.
    let selected = focused
        .and_then(|files| files.elements("AXSelectedRows").or_else(|_| files.elements("AXSelectedChildren")).ok());
    selected.is_some_and(|selected| selected.is_empty())
}

/// True while Spotlight or a similar panel floats above Finder and has the keyboard.
pub fn launcher_open() -> bool {
    windows::on_screen().iter().any(|window| {
        window.layer > 0
            && window.alpha > 0.0
            && window.bounds.height > 30.0
            && LAUNCHERS.contains(&window.owner.as_str())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nodes(list: &[(&str, &str, &str)]) -> Vec<Node> {
        list.iter()
            .map(|(role, subrole, id)| Node { role: (*role).into(), subrole: (*subrole).into(), id: (*id).into() })
            .collect()
    }

    const WINDOW: (&str, &str, &str) = ("AXWindow", "AXStandardWindow", "FinderWindow");

    #[test]
    fn focus_follows_the_trees_finder_reports() {
        let cases = [
            (
                nodes(&[("AXList", "", ""), ("AXScrollArea", "", ""), ("AXBrowser", "", "ColumnView"), WINDOW]),
                Focus::Files,
            ),
            (nodes(&[("AXOutline", "", "ListView"), ("AXScrollArea", "", "_NS:188"), WINDOW]), Focus::Files),
            (nodes(&[("AXOutline", "", "_NS:8"), ("AXScrollArea", "", ""), WINDOW]), Focus::Window),
            // The rename field hangs directly under the app.
            (nodes(&[("AXTextField", "", "ShrinkToFit Text Field"), ("AXApplication", "", "")]), Focus::Text),
            (nodes(&[("AXTextField", "AXSearchField", ""), ("AXToolbar", "", ""), WINDOW]), Focus::Text),
            (nodes(&[("AXTextArea", "", ""), ("AXWindow", "Quick Look", "")]), Focus::Other),
            (nodes(&[("AXGroup", "", ""), ("AXScrollArea", "", ""), ("AXApplication", "", "")]), Focus::Files),
            (nodes(&[("AXButton", "", ""), ("AXSheet", "", ""), WINDOW]), Focus::Other),
            (nodes(&[("AXButton", "", ""), ("AXWindow", "AXDialog", "")]), Focus::Other),
            (nodes(&[("AXApplication", "", "")]), Focus::Unknown),
            (Vec::new(), Focus::Unknown),
        ];
        for (tree, expected) in cases {
            assert_eq!(classify(&tree), expected, "{tree:?}");
        }
    }
}
