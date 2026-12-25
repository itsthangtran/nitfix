//! Reads Finder's windows through Accessibility. Identifiers such as `FinderWindow` and
//! `ListView` are the same in every language; titles and descriptions are not.

use crate::ctx::FINDER;
use anyhow::{Context, Result, bail};
use nitfix_platform::{
    Rect, apps,
    ax::{Element, Error},
    windows,
};
use std::{collections::HashSet, time::Duration};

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
    Files,
    Desktop,
    Sidebar,
    /// Renaming, searching or typing in any other field.
    Text,
    QuickLook,
    /// Dialogs, Get Info and other windows.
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

pub fn finder() -> Option<Element> {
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
        return Focus::QuickLook;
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
            Focus::Desktop
        }
        None => Focus::Unknown,
        Some(window) if window.id != "FinderWindow" => Focus::Other,
        Some(_) if nodes.iter().any(|node| FILE_VIEWS.contains(&node.id.as_str())) => Focus::Files,
        Some(_) if nodes.iter().any(|node| node.role == "AXOutline") => Focus::Sidebar,
        Some(_) => Focus::Other,
    }
}

pub fn focus() -> Focus {
    let Some(app) = finder() else { return Focus::Unknown };
    match app.element("AXFocusedUIElement") {
        Ok(element) => classify(&chain(element)),
        // With every window closed the desktop has the keyboard but reports no element.
        Err(Error::NoValue) if matches!(app.focused_window(), Err(Error::NoValue)) => Focus::Desktop,
        Err(_) => Focus::Unknown,
    }
}

/// Whether typing goes to a text field in another file manager. `None` when it does not tell.
pub fn types_text(bundle: &str) -> Option<bool> {
    let app = Element::app(apps::find(bundle).first()?.pid).with_timeout(Duration::from_millis(250));
    let role = app.element("AXFocusedUIElement").ok()?.string("AXRole").ok()?;
    Some(TEXT_ROLES.contains(&role.as_str()))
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

/// The search field replaces the search button in the toolbar while a search is open.
pub fn searching() -> bool {
    fn has_field(element: &Element, depth: u8) -> bool {
        element.elements("AXChildren").unwrap_or_default().iter().any(|child| {
            let role = child.string("AXRole").unwrap_or_default();
            (role == "AXTextField" && child.string("AXSubrole").is_ok_and(|kind| kind == "AXSearchField"))
                || (depth > 0 && role == "AXGroup" && has_field(child, depth - 1))
        })
    }
    let window = finder().and_then(|app| app.focused_window().ok());
    let children = window.and_then(|window| window.elements("AXChildren").ok()).unwrap_or_default();
    children.iter().any(|child| child.string("AXRole").is_ok_and(|role| role == "AXToolbar") && has_field(child, 2))
}

pub fn quick_look_open() -> bool {
    let windows = finder().and_then(|app| app.windows().ok()).unwrap_or_default();
    windows.iter().any(|window| window.string("AXSubrole").is_ok_and(|kind| kind == "Quick Look"))
}

fn browser_windows() -> Vec<Element> {
    let mut windows = finder().and_then(|app| app.windows().ok()).unwrap_or_default();
    windows.retain(|window| window.string("AXIdentifier").is_ok_and(|id| id == "FinderWindow"));
    windows
}

/// Brings one minimized window back when all are minimized. Returns false without any window.
pub fn reveal_window() -> bool {
    let windows = browser_windows();
    let hidden = |window: &&Element| window.flag("AXMinimized").unwrap_or(false);
    if let Some(first) = windows.first().filter(|_| windows.iter().all(|window| hidden(&window))) {
        let _ = first.set_flag("AXMinimized", false);
    }
    !windows.is_empty()
}

pub fn has_visible_window() -> bool {
    browser_windows().iter().any(|window| !window.flag("AXMinimized").unwrap_or(false))
}

pub fn window_title() -> Option<String> {
    finder()?.focused_window().ok()?.string("AXTitle").ok()
}

/// Shows the last tab of the front window, so a new tab opens behind it.
pub fn show_last_tab() -> bool {
    let window = finder().and_then(|app| app.focused_window().ok());
    let children = window.and_then(|window| window.elements("AXChildren").ok()).unwrap_or_default();
    let Some(bar) = children.iter().find(|child| child.string("AXRole").is_ok_and(|role| role == "AXTabGroup")) else {
        return false;
    };
    let tabs = bar.elements("AXChildren").unwrap_or_default();
    let last = tabs.iter().rfind(|tab| tab.string("AXSubrole").is_ok_and(|kind| kind == "AXTabButton"));
    last.is_some_and(|tab| tab.perform("AXPress").is_ok())
}

/// Items of the focused file view, and the attribute that selects them.
fn items(view: &Element) -> Result<(Vec<Element>, &'static str)> {
    if view.string("AXRole")? == "AXOutline" {
        return Ok((view.elements("AXRows")?, "AXSelectedRows"));
    }
    let mut items = Vec::new();
    for child in view.elements("AXChildren")? {
        if child.string("AXSubrole").is_ok_and(|kind| kind == "AXSectionList") {
            items.extend(child.elements("AXChildren")?);
        } else {
            items.push(child);
        }
    }
    Ok((items, "AXSelectedChildren"))
}

fn focused_view() -> Result<Element> {
    let view = finder().context("Finder is not running")?.element("AXFocusedUIElement")?;
    if !matches!(classify(&chain(view.clone())), Focus::Files | Focus::Desktop) {
        bail!("Click a file or an empty area in Finder first");
    }
    Ok(view)
}

pub fn invert_selection() -> Result<()> {
    let view = focused_view()?;
    let (mut items, attribute) = items(&view)?;
    let selected = match view.elements(attribute) {
        Ok(selected) => selected,
        Err(Error::NoValue) => Vec::new(),
        Err(problem) => return Err(problem.into()),
    };
    // Finder lists selected items in view order, so one pass is enough. The fallback keeps the
    // result right if that ever changes.
    let mut left = selected.iter().peekable();
    items.retain(|item| left.next_if(|next| *next == item).is_none());
    if left.peek().is_some() {
        items.retain(|item| !selected.contains(item));
    }
    Ok(view.set_elements(attribute, &items)?)
}

fn item_name(item: &Element, depth: u8) -> Option<String> {
    if let Ok(name) = item.string("AXFilename") {
        return Some(name);
    }
    if depth == 0 {
        return None;
    }
    item.elements("AXChildren").ok()?.iter().find_map(|child| item_name(child, depth - 1))
}

/// Selects the item with this name, unless something is selected already.
pub fn select_named(name: &str, give_up: std::time::Instant) -> Result<bool> {
    let view = focused_view()?;
    let (items, attribute) = items(&view)?;
    if view.elements(attribute).is_ok_and(|selected| !selected.is_empty()) {
        return Ok(true);
    }
    for item in items {
        if std::time::Instant::now() > give_up {
            break;
        }
        if item_name(&item, 2).is_some_and(|found| found == name) {
            view.set_elements(attribute, std::slice::from_ref(&item))?;
            // Not every view offers this, and the selection is already right.
            let _ = item.perform("AXScrollToVisible");
            return Ok(true);
        }
    }
    Ok(false)
}

fn find_view(element: &Element, id: &str, depth: u8) -> Option<Element> {
    element.elements("AXChildren").ok()?.into_iter().find_map(|child| {
        if child.string("AXIdentifier").is_ok_and(|found| found == id) {
            return Some(child);
        }
        let inside = depth > 0 && child.string("AXRole").is_ok_and(|role| role == "AXSplitGroup");
        inside.then(|| find_view(&child, id, depth - 1)).flatten()
    })
}

/// Where the resize handle of a column is. With permanent scroll bars it sits below the bar,
/// otherwise the whole divider works.
fn handle(column: Rect, bar: Option<Rect>) -> (f64, f64) {
    let y = column.y + column.height - 11.0;
    match bar {
        Some(bar) if bar.height < column.height - 5.0 => (bar.center().0, y),
        _ => (column.x + column.width, y),
    }
}

/// A resize handle that can be clicked in the front window's column view.
pub fn column_handle() -> Result<(f64, f64)> {
    let app = finder().context("Finder is not running")?;
    let window = app.focused_window().context("Open a Finder window first")?;
    let browser = find_view(&window, "ColumnView", 3).context("The front Finder window is not in column view")?;
    let outer = browser.elements("AXChildren")?.into_iter().next().context("The column view is empty")?;
    let shown = outer.frame()?;
    for column in outer.elements("AXChildren")? {
        let Ok(children) = column.elements("AXChildren") else { continue };
        let role = |child: &&Element, name: &str| child.string("AXRole").is_ok_and(|role| role == name);
        if !children.iter().any(|child| role(&child, "AXList")) {
            continue;
        }
        let bar = children.iter().find(|child| role(child, "AXScrollBar")).and_then(|bar| bar.frame().ok());
        let point = handle(column.frame()?, bar);
        let reachable = shown.contains(point) && Element::at_position(point).and_then(|top| top.pid()) == app.pid();
        if reachable {
            return Ok(point);
        }
    }
    bail!("Make the Finder window fully visible first")
}

/// True when the point is on a place in the sidebar of a Finder window, not on a section title.
pub fn sidebar_item_at(point: (f64, f64)) -> bool {
    let (Some(app), Ok(element)) = (finder(), Element::at_position(point)) else { return false };
    if app.pid() != element.pid() {
        return false;
    }
    let nodes = chain(element);
    let row = nodes.iter().any(|node| node.role == "AXRow");
    row && classify(&nodes) == Focus::Sidebar && nodes.iter().all(|node| node.id != "xSidebarHeader")
}

/// The frame of Finder's Dock icon when it is under the point.
pub fn dock_icon_at(point: (f64, f64)) -> Option<Rect> {
    let item = Element::at_position(point).ok()?;
    if item.string("AXSubrole").ok()? != "AXApplicationDockItem" {
        return None;
    }
    let finder = apps::find(FINDER).into_iter().next()?;
    (item.string("AXTitle").ok()? == finder.name).then(|| item.frame().ok()).flatten()
}

/// True while the app switcher is open with Finder picked.
pub fn switcher_on_finder() -> bool {
    let picked = || {
        let dock = Element::app(apps::find("com.apple.dock").first()?.pid);
        let lists = dock.elements("AXChildren").ok()?;
        let list =
            lists.iter().find(|list| list.string("AXSubrole").is_ok_and(|kind| kind == "AXProcessSwitcherList"))?;
        let name = list.elements("AXSelectedChildren").ok()?.first()?.string("AXTitle").ok()?;
        Some(name == apps::find(FINDER).first()?.name)
    };
    picked().unwrap_or(false)
}

/// Presses a menu item by its shortcut character with only Command.
pub fn press_menu(character: &str) -> Result<()> {
    let bar = finder().context("Finder is not running")?.element("AXMenuBar")?;
    let mut seen = HashSet::new();
    for menu in bar.elements("AXChildren")? {
        for list in menu.elements("AXChildren")? {
            for item in list.elements("AXChildren")? {
                let Ok(found) = item.string("AXMenuItemCmdChar") else { continue };
                if found == character && seen.insert(found) {
                    return Ok(item.perform("AXPress")?);
                }
            }
        }
    }
    bail!("Finder has no menu item for this")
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
            (nodes(&[("AXOutline", "", "_NS:8"), ("AXScrollArea", "", ""), WINDOW]), Focus::Sidebar),
            // The rename field hangs directly under the app.
            (nodes(&[("AXTextField", "", "ShrinkToFit Text Field"), ("AXApplication", "", "")]), Focus::Text),
            (nodes(&[("AXTextField", "AXSearchField", ""), ("AXToolbar", "", ""), WINDOW]), Focus::Text),
            (nodes(&[("AXTextArea", "", ""), ("AXWindow", "Quick Look", "")]), Focus::QuickLook),
            (nodes(&[("AXGroup", "", ""), ("AXScrollArea", "", ""), ("AXApplication", "", "")]), Focus::Desktop),
            (nodes(&[("AXButton", "", ""), ("AXSheet", "", ""), WINDOW]), Focus::Other),
            (nodes(&[("AXButton", "", ""), ("AXWindow", "AXDialog", "")]), Focus::Other),
            (nodes(&[("AXApplication", "", "")]), Focus::Unknown),
            (Vec::new(), Focus::Unknown),
        ];
        for (tree, expected) in cases {
            assert_eq!(classify(&tree), expected, "{tree:?}");
        }
    }

    #[test]
    fn the_handle_is_under_a_permanent_scroll_bar_and_on_the_divider_otherwise() {
        let column = Rect { x: 197.0, y: 112.0, width: 245.0, height: 460.0 };
        let bar = |height| Some(Rect { x: 424.0, y: 111.0, width: 19.0, height });
        assert_eq!(handle(column, bar(447.0)), (433.5, 561.0));
        assert_eq!(handle(column, bar(462.0)), (442.0, 561.0));
        assert_eq!(handle(column, None), (442.0, 561.0));
    }
}
