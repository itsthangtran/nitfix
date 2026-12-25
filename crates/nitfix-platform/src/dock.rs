//! Dock tiles: where they are, what they stand for, and the actions the Dock offers on them.

use crate::{Rect, apps, defaults, mission_control, mission_control::Raw, process, synth};
use anyhow::Result;
use nitfix_core::{Mods, MouseButton, Synth};
use objc2_core_foundation::{CFBoolean, CFURL};
use objc2_core_graphics::{CGEvent, CGEventTapLocation};
use objc2_foundation::NSURL;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};

const DOCK: &str = "com.apple.dock";

#[derive(Clone, Debug, PartialEq)]
pub enum Tile {
    App {
        bundle: String,
        running: bool,
    },
    Folder {
        path: PathBuf,
    },
    /// Files, minimized windows, separators and the Trash.
    Other,
}

struct Handle(Raw);

// AXUIElement is an immutable reference; its calls are messages that any thread may send.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

pub struct Item {
    pub tile: Tile,
    pub frame: Rect,
    handle: Handle,
}

impl Item {
    /// What a click does: opens the app or the folder's stack.
    pub fn press(&self) -> Result<()> {
        mission_control::perform(&self.handle.0, "AXPress")
    }

    /// Shows this app's windows in App Exposé. Leaves App Exposé when they already show.
    pub fn show_windows(&self) -> Result<()> {
        mission_control::perform(&self.handle.0, "AXShowExpose")
    }
}

/// Tiles in screen order. While the Dock is hidden their frames lie outside the display.
pub fn items() -> Vec<Item> {
    let Some(dock) = apps::find(DOCK).into_iter().next() else { return Vec::new() };
    let lists = mission_control::children(&mission_control::app(dock.pid));
    let Some(list) = lists.iter().find(|list| mission_control::text(list, "AXRole").as_deref() == Some("AXList"))
    else {
        return Vec::new();
    };
    mission_control::children(list).into_iter().filter_map(read).collect()
}

fn read(item: Raw) -> Option<Item> {
    let frame = mission_control::frame(&item)?;
    let tile = match mission_control::text(&item, "AXSubrole").as_deref() {
        Some("AXApplicationDockItem") => {
            let running = mission_control::attribute(&item, "AXIsApplicationRunning")
                .is_some_and(|value| value.downcast_ref::<CFBoolean>().is_some_and(CFBoolean::as_bool));
            path(&item).and_then(|path| bundle(&path)).map_or(Tile::Other, |bundle| Tile::App { bundle, running })
        }
        Some("AXFolderDockItem") => path(&item).map_or(Tile::Other, |path| Tile::Folder { path }),
        _ => Tile::Other,
    };
    Some(Item { tile, frame, handle: Handle(item) })
}

fn path(item: &Raw) -> Option<PathBuf> {
    let url = mission_control::attribute(item, "AXURL")?.downcast::<CFURL>().ok()?;
    let url: &NSURL = url.as_ref();
    url.to_file_path()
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

/// Presses the left button without releasing it, to hand a held press back to the Dock. The
/// release the user makes later completes it.
pub fn press_down(at: (f64, f64)) {
    let events = synth::build(&Synth::Click { button: MouseButton::Left, at, mods: Mods::default() });
    if let Some(down) = events.first() {
        CGEvent::post(CGEventTapLocation::SessionEventTap, Some(down));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Apps,
    /// Next to the Trash.
    Files,
}

/// Adds an empty tile at the end of a section and restarts the Dock.
pub fn add_spacer(section: Section, small: bool) -> Result<()> {
    add_spacer_to(DOCK, section, small)?;
    defaults::restart("Dock");
    Ok(())
}

fn add_spacer_to(domain: &str, section: Section, small: bool) -> Result<()> {
    let key = if section == Section::Apps { "persistent-apps" } else { "persistent-others" };
    let kind = if small { "small-spacer-tile" } else { "spacer-tile" };
    let tile = format!("<dict><key>tile-data</key><dict/><key>tile-type</key><string>{kind}</string></dict>");
    process::run("/usr/bin/defaults", &["write", domain, key, "-array-add", &tile], Duration::from_secs(5)).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn spacers_are_appended_and_keep_existing_tiles() -> Result<()> {
        let dir = std::env::temp_dir().canonicalize()?.join(format!("nitfix-dock-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let file = dir.join("dock").to_string_lossy().into_owned();
        add_spacer_to(&file, Section::Apps, false)?;
        add_spacer_to(&file, Section::Apps, true)?;
        add_spacer_to(&file, Section::Files, true)?;
        let domain = defaults::Domain::app(file);
        let tile = |kind: &str| json!({"tile-data": {}, "tile-type": kind});
        assert_eq!(domain.read("persistent-apps")?, Some(json!([tile("spacer-tile"), tile("small-spacer-tile")])));
        assert_eq!(domain.read("persistent-others")?, Some(json!([tile("small-spacer-tile")])));
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
