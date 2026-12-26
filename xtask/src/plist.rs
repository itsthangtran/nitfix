use crate::process::run;
use anyhow::Result;
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

pub const BUNDLE_ID: &str = "io.github.itsthangtran.nitfix";

pub fn app_info(version: &str) -> Value {
    json!({
        "CFBundleDevelopmentRegion": "en",
        "CFBundleDisplayName": "Nitfix",
        "CFBundleExecutable": "nitfix",
        "CFBundleIconFile": "AppIcon",
        "CFBundleIdentifier": BUNDLE_ID,
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleName": "Nitfix",
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": version,
        "CFBundleSupportedPlatforms": ["MacOSX"],
        "CFBundleVersion": version,
        "LSApplicationCategoryType": "public.app-category.utilities",
        "LSMinimumSystemVersion": "27.0",
        "LSUIElement": true,
        "NSHighResolutionCapable": true,
        "NSAppleEventsUsageDescription": "Nitfix controls other apps for the fixes you turn on.",
        "NSDesktopFolderUsageDescription": "Nitfix finds new screenshots on your desktop and makes files where you ask for them.",
        "NSDocumentsFolderUsageDescription": "Nitfix finds new screenshots in Documents and makes files where you ask for them.",
        "NSDownloadsFolderUsageDescription": "Nitfix finds new screenshots in Downloads and makes files where you ask for them.",
        "NSNetworkVolumesUsageDescription": "Nitfix makes files on network volumes where you ask for them.",
        "NSRemovableVolumesUsageDescription": "Nitfix makes files on removable volumes where you ask for them.",
        "NSScreenCaptureUsageDescription": "Nitfix reads the screen for the capture actions you run.",
    })
}

pub fn write(value: &Value, path: &Path) -> Result<()> {
    fs::write(path, value.to_string())?;
    run(Command::new("plutil").args(["-convert", "xml1"]).arg(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plutil_accepts_the_info_plist() {
        let path = std::env::temp_dir().join(format!("nitfix-info-{}.plist", std::process::id()));
        write(&app_info("1.2.3"), &path).expect("write plist");
        let text = fs::read_to_string(&path).expect("read plist");
        fs::remove_file(&path).expect("remove plist");
        assert!(text.starts_with("<?xml"));
        assert!(text.contains("<string>1.2.3</string>"));
    }
}
