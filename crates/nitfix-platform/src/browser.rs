//! Installed web browsers.

use crate::apps;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSArray, NSBundle, NSObjectProtocol, NSString, NSURL};

#[derive(Clone, Debug, PartialEq)]
pub struct Browser {
    pub bundle: String,
    pub name: String,
    pub path: String,
}

/// Apps that open both web links and web pages, sorted by name.
pub fn all() -> Vec<Browser> {
    let mut found: Vec<Browser> = Vec::new();
    let Some(link) = NSURL::URLWithString(&NSString::from_str("https://example.com")) else { return found };
    for url in NSWorkspace::sharedWorkspace().URLsForApplicationsToOpenURL(&link).iter() {
        let Some(path) = url.to_file_path() else { continue };
        let Some(bundle) = apps::bundle_id(&path) else { continue };
        if found.iter().any(|browser| browser.bundle == bundle) || !opens_pages(&url) {
            continue;
        }
        let name = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
        found.push(Browser { bundle, name, path: path.to_string_lossy().into_owned() });
    }
    found.sort_by_key(|browser| browser.name.to_lowercase());
    found
}

/// Link routers and download tools claim `https` too, but only browsers also claim web pages.
fn opens_pages(app: &NSURL) -> bool {
    let types = NSBundle::bundleWithURL(app)
        .and_then(|bundle| bundle.objectForInfoDictionaryKey(&NSString::from_str("CFBundleDocumentTypes")));
    types.and_then(|types| types.downcast::<NSArray>().ok()).is_some_and(|types| {
        let text = types.description().to_string().to_lowercase();
        text.contains("public.html") || text.contains("public.xhtml") || text.contains("htm")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safari_is_a_browser() {
        assert!(all().iter().any(|browser| browser.bundle == "com.apple.Safari"));
    }
}
