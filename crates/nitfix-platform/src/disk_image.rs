//! Mounted disk images and the license window macOS shows before mounting one.

use crate::{apps, ax::Element, process};
use anyhow::{Context, Result, anyhow, bail};
use objc2_foundation::{NSFileManager, NSURL};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

const HDIUTIL: &str = "/usr/bin/hdiutil";
const LICENSE_AGENT: &str = "com.apple.frameworks.diskimages.diuiagent";

/// The image file behind a mounted volume. `None` for other disks.
pub fn source(volume: &Path) -> Result<Option<PathBuf>> {
    let info = process::run(HDIUTIL, &["info"], Duration::from_secs(10))?;
    Ok(find_source(&info, volume))
}

fn find_source(info: &str, volume: &Path) -> Option<PathBuf> {
    info.split("\n====").find_map(|image| {
        let mounted = image
            .lines()
            .filter(|line| line.starts_with("/dev/"))
            .any(|line| line.splitn(3, '\t').nth(2).is_some_and(|mount| Path::new(mount) == volume));
        let path = image.lines().find_map(|line| line.strip_prefix("image-path")?.trim_start().strip_prefix(": "))?;
        mounted.then(|| PathBuf::from(path))
    })
}

/// Waits a moment for apps that still read from it.
pub fn eject(volume: &Path) -> Result<()> {
    let mut result = Ok(());
    for _ in 0..5 {
        result = process::run(HDIUTIL, &["detach".as_ref(), volume.as_os_str()], Duration::from_secs(20)).map(drop);
        if result.is_ok() || !volume.exists() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    result.with_context(|| format!("{} could not be ejected", volume.display()))
}

/// Moves an item to the Trash, where macOS renames it if the name is taken. Returns its new place.
pub fn trash(path: &Path) -> Result<PathBuf> {
    let url = NSURL::from_file_path(path).ok_or_else(|| anyhow!("{} is not a valid path", path.display()))?;
    let mut moved = None;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, Some(&mut moved))
        .map_err(|error| anyhow!("{}", error.localizedDescription()))?;
    moved.and_then(|url| url.to_file_path()).ok_or_else(|| anyhow!("The Trash did not report the item"))
}

/// Presses Agree in the license window of a disk image that is being opened. `false` when no
/// such window shows.
pub fn accept_license() -> Result<bool> {
    for agent in apps::find(LICENSE_AGENT) {
        for window in Element::app(agent.pid).windows().unwrap_or_default() {
            let parts = window.elements("AXChildren").unwrap_or_default();
            // Only the license window has a text to read. A password prompt has none.
            let has_text = parts.iter().filter(|part| role(part) == "AXScrollArea").any(|area| {
                area.elements("AXChildren").unwrap_or_default().iter().any(|part| role(part) == "AXTextArea")
            });
            let buttons: Vec<_> = parts
                .iter()
                .filter(|part| role(part) == "AXButton" && part.string("AXSubrole").is_err())
                .filter_map(|part| Some((part, part.frame().ok()?.x)))
                .collect();
            if !has_text {
                continue;
            }
            let Some(agree) = agree_button(&buttons.iter().map(|(_, x)| *x).collect::<Vec<_>>()) else {
                bail!("The license window has an unknown layout");
            };
            buttons[agree].0.perform("AXPress")?;
            return Ok(true);
        }
    }
    Ok(false)
}

fn role(element: &Element) -> String {
    element.string("AXRole").unwrap_or_default()
}

/// Print, Save, Disagree and Agree stand from left to right. Their titles come from the image and
/// can be in any language.
fn agree_button(lefts: &[f64]) -> Option<usize> {
    if lefts.len() != 4 {
        return None;
    }
    (0..lefts.len()).max_by(|a, b| lefts[*a].total_cmp(&lefts[*b]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const INFO: &str = "framework       : 710.60.3\nimages          : 2\n================================================\n\
        image-path      : /private/tmp/My : App.dmg\nimage-type      : UDIF\n/dev/disk4\tGUID_partition_scheme\t\n\
        /dev/disk5s1\t41504653-0000-11AA\t/Volumes/Sample\n================================================\n\
        image-path      : /tmp/two.dmg\n/dev/disk7s1\t41504653-0000-11AA\t/Volumes/Sample 1";

    #[test]
    fn a_volume_is_matched_to_its_own_image() {
        assert_eq!(find_source(INFO, Path::new("/Volumes/Sample")), Some("/private/tmp/My : App.dmg".into()));
        assert_eq!(find_source(INFO, Path::new("/Volumes/Sample 1")), Some("/tmp/two.dmg".into()));
        assert_eq!(find_source(INFO, Path::new("/Volumes/USB")), None);
    }

    #[test]
    fn only_the_known_license_layout_is_accepted() {
        assert_eq!(agree_button(&[754.0, 660.0, 446.0, 379.0]), Some(0));
        assert_eq!(agree_button(&[754.0, 660.0]), None);
    }
}
