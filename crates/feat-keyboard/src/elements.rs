//! Finds and presses parts of other apps' interfaces. Everything here can block for a moment.

use anyhow::{Result, bail};
use nitfix_platform::{
    Rect, apps,
    ax::{Element, Error},
    windows::{self, Window},
};
use std::time::{Duration, Instant};

pub const MENU_BAR_AGENT: &str = "com.apple.MenuBarAgent";

/// The running app with this bundle id.
pub fn app(bundle: &str) -> Option<(i32, Element)> {
    apps::find(bundle).first().map(|app| (app.pid, Element::app(app.pid)))
}

pub fn has(element: &Element, attribute: &str, value: &str) -> bool {
    element.string(attribute).is_ok_and(|found| found == value)
}

/// Depth-first search through children, `depth` levels down.
pub fn search(root: &Element, depth: usize, wanted: &dyn Fn(&Element) -> bool) -> Option<Element> {
    if wanted(root) {
        return Some(root.clone());
    }
    let children = if depth == 0 { return None } else { root.elements("AXChildren").unwrap_or_default() };
    children.iter().find_map(|child| search(child, depth - 1, wanted))
}

/// Presses an element. An app that shows a menu or closes itself may answer too late, which is
/// not a failure.
pub fn press(element: &Element) -> Result<()> {
    act(element, "AXPress")
}

pub fn act(element: &Element, action: &str) -> Result<()> {
    match element.perform(action) {
        Ok(()) | Err(Error::Timeout | Error::Gone) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

/// Polls until `check` finds something.
pub fn wait<T>(limit: Duration, mut check: impl FnMut() -> Option<T>) -> Option<T> {
    let end = Instant::now() + limit;
    loop {
        if let Some(found) = check() {
            return Some(found);
        }
        if Instant::now() >= end {
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A menu bar item of `bundle`: the one with one of these identifiers, or the first when empty.
pub fn menu_bar_item(bundle: &str, identifiers: &[&str]) -> Result<(i32, Element)> {
    let Some((pid, app)) = app(bundle) else { bail!("The menu bar item is not running") };
    let bar = app.element("AXExtrasMenuBar")?;
    let found = search(&bar, 3, &|element| {
        has(element, "AXRole", "AXMenuBarItem")
            && (identifiers.is_empty()
                || element.string("AXIdentifier").is_ok_and(|id| identifiers.contains(&id.as_str())))
    });
    match found {
        Some(item) => Ok((pid, item)),
        None => bail!("The menu bar item is not visible"),
    }
}

/// The window an item with this frame has open below the menu bar.
pub fn popover(windows: &[Window], pid: i32, item: Rect) -> bool {
    const SMALLEST: f64 = 60.0;
    windows.iter().any(|window| {
        let bounds = window.bounds;
        window.pid == pid
            && window.layer > 0
            && bounds.height > SMALLEST
            && bounds.y < item.y + item.height + SMALLEST
            && bounds.x < item.x + item.width
            && item.x < bounds.x + bounds.width
    })
}

pub fn has_popover(pid: i32, item: &Element) -> Result<bool> {
    Ok(popover(&windows::on_screen(), pid, item.frame()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_window_below_the_item_counts_as_its_popover() {
        let item = Rect { x: 597.0, y: 3.0, width: 59.0, height: 24.0 };
        let window = |pid, layer, x, y, height| Window {
            id: 1,
            pid,
            owner: String::new(),
            title: None,
            bounds: Rect { x, y, width: 408.0, height },
            layer,
            alpha: 1.0,
            on_screen: true,
        };
        assert!(popover(&[window(1, 101, 423.0, 31.0, 960.0)], 1, item));
        assert!(!popover(&[window(2, 101, 423.0, 31.0, 960.0)], 1, item));
        assert!(!popover(&[window(1, 0, 423.0, 31.0, 960.0)], 1, item));
        assert!(!popover(&[window(1, 24, 423.0, 0.0, 30.0)], 1, item));
        assert!(!popover(&[window(1, 101, 700.0, 31.0, 960.0)], 1, item));
    }
}
