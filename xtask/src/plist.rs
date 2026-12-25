use crate::process::run;
use anyhow::Result;
use nitfix_core::{Descriptor, Kind};
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

pub const BUNDLE_ID: &str = "io.github.itsthangtran.nitfix";

/// Files that Export app settings makes and Import app settings opens.
const APP_SETTINGS: &str = "io.github.itsthangtran.nitfix.app-settings";

/// The engine's Services provider implements `runNitfixService:userData:error:`.
const SERVICE_MESSAGE: &str = "runNitfixService";

pub fn app_info(version: &str, catalog: &[Descriptor]) -> Value {
    json!({
        "CFBundleDevelopmentRegion": "en",
        "CFBundleDocumentTypes": [{
            "CFBundleTypeName": "App settings",
            "CFBundleTypeRole": "Editor",
            "LSHandlerRank": "Owner",
            "LSItemContentTypes": [APP_SETTINGS],
        }],
        "CFBundleDisplayName": "Nitfix",
        "CFBundleExecutable": "nitfix",
        "CFBundleIconFile": "AppIcon",
        "CFBundleIdentifier": BUNDLE_ID,
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleName": "Nitfix",
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": version,
        "CFBundleSupportedPlatforms": ["MacOSX"],
        "CFBundleURLTypes": [{ "CFBundleURLName": BUNDLE_ID, "CFBundleURLSchemes": ["nitfix"] }],
        "CFBundleVersion": version,
        "LSApplicationCategoryType": "public.app-category.utilities",
        "LSMinimumSystemVersion": "27.0",
        "LSUIElement": true,
        "NSHighResolutionCapable": true,
        "NSAppleEventsUsageDescription": "Nitfix controls other apps for the fixes you turn on.",
        "NSAudioCaptureUsageDescription": "Nitfix listens to app audio only for the sound fixes you turn on.",
        "NSBluetoothAlwaysUsageDescription": "Nitfix works with your audio devices for the sound fixes you turn on.",
        "NSDesktopFolderUsageDescription": "Nitfix changes files on your desktop when you run a file action on them.",
        "NSDocumentsFolderUsageDescription": "Nitfix changes files in Documents when you run a file action on them.",
        "NSDownloadsFolderUsageDescription": "Nitfix changes files in Downloads when you run a file action on them.",
        "NSMicrophoneUsageDescription": "Nitfix uses the microphone for the audio fixes you turn on.",
        "NSNetworkVolumesUsageDescription": "Nitfix changes files on network volumes when you run a file action on them.",
        "NSRemovableVolumesUsageDescription": "Nitfix changes files on removable volumes when you run a file action on them.",
        "NSScreenCaptureUsageDescription": "Nitfix reads the screen for the capture actions you run.",
        "NSServices": services(catalog),
        "UTExportedTypeDeclarations": [{
            "UTTypeIdentifier": APP_SETTINGS,
            "UTTypeDescription": "App settings",
            "UTTypeConformsTo": ["com.apple.property-list"],
            "UTTypeTagSpecification": { "public.filename-extension": ["app-settings"] },
        }],
    })
}

fn services(catalog: &[Descriptor]) -> Vec<Value> {
    catalog.iter().filter(|entry| entry.kind == Kind::Service).map(service).collect()
}

fn service(entry: &Descriptor) -> Value {
    // The catalog marks Finder-only services at the start of the detail text.
    let context = if entry.detail.starts_with("Finder") {
        json!({ "NSApplicationIdentifier": "com.apple.finder" })
    } else {
        json!({})
    };
    let mut service = json!({
        "NSMenuItem": { "default": entry.title },
        "NSMessage": SERVICE_MESSAGE,
        "NSPortName": "Nitfix",
        "NSUserData": entry.slug,
        "NSRequiredContext": context,
    });
    let (key, types) = accepted(entry.slug);
    service[key] = json!(types);
    service
}

fn accepted(slug: &str) -> (&'static str, &'static [&'static str]) {
    match slug {
        "service.open-urls" | "service.copy-urls" => ("NSSendTypes", &["public.utf8-plain-text", "public.url"]),
        "service.scan-qr-code" => ("NSSendFileTypes", &["public.image"]),
        "service.rename-with-ai" => ("NSSendFileTypes", &["public.image", "com.adobe.pdf"]),
        "service.open-in-terminal"
        | "service.new-folder-inside"
        | "service.flatten-folder"
        | "service.combine-folders" => ("NSSendFileTypes", &["public.folder"]),
        _ => ("NSSendFileTypes", &["public.item"]),
    }
}

/// Rows the Shortcuts extension offers in Run Nitfix Action.
pub fn actions(catalog: &[Descriptor]) -> Value {
    catalog
        .iter()
        .filter(|entry| entry.kind != Kind::Behavior)
        .map(|entry| json!({ "id": entry.slug, "title": entry.title, "detail": entry.detail }))
        .collect()
}

pub fn write(value: &Value, path: &Path) -> Result<()> {
    fs::write(path, value.to_string())?;
    run(Command::new("plutil").args(["-convert", "xml1"]).arg(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nitfix_core::CATALOG;

    fn find(slug: &str) -> Value {
        services(CATALOG).into_iter().find(|service| service["NSUserData"] == slug).expect("service")
    }

    #[test]
    fn only_service_rows_become_services() {
        let slugs: Vec<_> =
            CATALOG.iter().filter(|entry| entry.kind == Kind::Service).map(|entry| entry.slug).collect();
        let written = services(CATALOG);
        assert!(!slugs.is_empty());
        assert_eq!(written.iter().filter_map(|service| service["NSUserData"].as_str()).collect::<Vec<_>>(), slugs);
    }

    #[test]
    fn services_ask_for_the_input_they_act_on() {
        assert_eq!(find("service.copy-urls")["NSSendTypes"][0], "public.utf8-plain-text");
        assert!(find("service.copy-urls").get("NSSendFileTypes").is_none());
        assert_eq!(find("service.copy-path")["NSSendFileTypes"], json!(["public.item"]));
    }

    #[test]
    fn finder_only_services_stay_in_finder() {
        assert_eq!(find("service.lock")["NSRequiredContext"]["NSApplicationIdentifier"], "com.apple.finder");
        assert_eq!(find("service.copy-path")["NSRequiredContext"], json!({}));
    }

    #[test]
    fn plutil_accepts_the_info_plist() {
        let path = std::env::temp_dir().join(format!("nitfix-info-{}.plist", std::process::id()));
        write(&app_info("1.2.3", CATALOG), &path).expect("write plist");
        let text = fs::read_to_string(&path).expect("read plist");
        fs::remove_file(&path).expect("remove plist");
        assert!(text.starts_with("<?xml"));
        assert!(text.contains("<string>1.2.3</string>"));
    }

    #[test]
    fn behaviors_are_not_offered_as_actions() {
        let actions = actions(CATALOG);
        let has = |slug: &str| actions.as_array().is_some_and(|all| all.iter().any(|action| action["id"] == slug));
        assert!(has("service.copy-path"));
        assert!(!has("finder-cut-paste"));
    }
}
