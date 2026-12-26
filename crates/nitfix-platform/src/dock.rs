//! Where the apps in the Dock are.

use crate::{Rect, apps, ax::Element};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Mutex,
};

/// The tile of an app.
pub struct Tile {
    pub bundle: String,
    pub frame: Rect,
}

/// While the Dock is hidden the frames lie outside the display.
pub fn tiles() -> Vec<Tile> {
    let children = |element: &Element| element.elements("AXChildren").unwrap_or_default();
    let Some(dock) = apps::find("com.apple.dock").into_iter().next() else { return Vec::new() };
    let lists = children(&Element::app(dock.pid));
    let list = lists.iter().find(|list| list.string("AXRole").is_ok_and(|role| role == "AXList"));
    list.map(children).unwrap_or_default().iter().filter_map(read).collect()
}

fn read(item: &Element) -> Option<Tile> {
    if item.string("AXSubrole").ok()? != "AXApplicationDockItem" {
        return None;
    }
    Some(Tile { bundle: bundle(&item.path("AXURL").ok()?)?, frame: item.frame().ok()? })
}

/// Remembers answers, because the Dock is read often and app bundles rarely change.
fn bundle(path: &Path) -> Option<String> {
    static KNOWN: Mutex<Option<HashMap<PathBuf, String>>> = Mutex::new(None);
    let mut known = KNOWN.lock().ok()?;
    let known = known.get_or_insert_default();
    if let Some(bundle) = known.get(path) {
        return Some(bundle.clone());
    }
    let bundle = apps::bundle_id(path)?;
    known.insert(path.to_owned(), bundle.clone());
    Some(bundle)
}
