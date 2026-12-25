//! Share extensions, AirDrop, and links found in text.

use crate::{apps, main_thread};
use anyhow::{Context, Result, anyhow, bail};
use objc2::{msg_send, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{NSSharingService, NSSharingServiceNameSendViaAirDrop};
use objc2_foundation::{NSArray, NSDataDetector, NSMatchingOptions, NSRange, NSString, NSTextCheckingType, NSURL};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
};

pub const AIRDROP: &str = "com.apple.share.AirDrop.send";
pub const MAIL: &str = "com.apple.share.Mail.compose";
pub const MESSAGES: &str = "com.apple.share.Messages.window";

#[derive(Clone, Debug, PartialEq)]
pub struct Service {
    /// Bundle id of the share extension.
    pub id: String,
    pub title: String,
}

thread_local! {
    /// A service ends its work when it is released, so the last one stays. Main thread only.
    static ACTIVE: RefCell<Option<Retained<NSSharingService>>> = const { RefCell::new(None) };
}

fn items(paths: &[PathBuf]) -> Result<Retained<NSArray>> {
    let urls = paths
        .iter()
        .map(|path| {
            let url = NSURL::from_file_path(path).with_context(|| format!("{} is not a valid path", path.display()))?;
            Ok(Retained::<AnyObject>::from(url))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(NSArray::from_retained_slice(&urls))
}

fn id(service: &NSSharingService) -> String {
    let name: Option<Retained<NSString>> = unsafe {
        let known: bool = msg_send![service, respondsToSelector: objc2::sel!(name)];
        if known { msg_send![service, name] } else { None }
    };
    name.unwrap_or_else(|| service.title()).to_string()
}

#[allow(deprecated, reason = "the replacement is a finished menu item, and Finder needs plain rows")]
fn available(paths: &[PathBuf]) -> Result<Retained<NSArray<NSSharingService>>> {
    Ok(unsafe { NSSharingService::sharingServicesForItems(&*items(paths)?) })
}

/// Share extensions that accept these items. The first call after launch is slow.
pub fn services(paths: &[PathBuf]) -> Result<Vec<Service>> {
    let paths = paths.to_vec();
    main_thread::call(move || {
        Ok(available(&paths)?
            .iter()
            .map(|service| Service { id: id(&service), title: service.title().to_string() })
            .collect())
    })?
}

/// Opens a share extension with the items.
pub fn share(paths: &[PathBuf], service: &str) -> Result<()> {
    let (paths, wanted) = (paths.to_vec(), service.to_owned());
    main_thread::call(move || {
        let found = available(&paths)?.iter().find(|service| id(service) == wanted);
        perform(found.ok_or_else(|| anyhow!("This share service cannot take the selected items"))?, &paths)
    })?
}

pub fn airdrop(paths: &[PathBuf]) -> Result<()> {
    let paths = paths.to_vec();
    main_thread::call(move || {
        let service = NSSharingService::sharingServiceNamed(unsafe { NSSharingServiceNameSendViaAirDrop })
            .ok_or_else(|| anyhow!("AirDrop is not available on this Mac"))?;
        perform(service, &paths)
    })?
}

fn perform(service: Retained<NSSharingService>, paths: &[PathBuf]) -> Result<()> {
    let items = items(paths)?;
    if !unsafe { service.canPerformWithItems(Some(&items)) } {
        bail!("{} cannot share these items", service.title());
    }
    crate::panels::come_forward();
    unsafe { service.performWithItems(&items) };
    ACTIVE.with_borrow_mut(|active| *active = Some(service));
    Ok(())
}

/// The app that opens email links.
pub fn mail_app() -> Option<String> {
    apps::default_for_scheme("mailto")
}

/// Web and app links found in text, in order. Email addresses are not links here.
pub fn links(text: &str) -> Result<Vec<String>> {
    let detector = NSDataDetector::dataDetectorWithTypes_error(NSTextCheckingType::Link.0)
        .map_err(|error| anyhow!("{}", error.localizedDescription()))?;
    let text = NSString::from_str(text);
    let range = NSRange { location: 0, length: text.length() };
    let found = detector.matchesInString_options_range(&text, NSMatchingOptions(0), range);
    Ok(found
        .iter()
        .filter_map(|link| Some(link.URL()?.absoluteString()?.to_string()))
        .filter(|link| !link.starts_with("mailto:"))
        .collect())
}

/// The `file:` URL of a path, percent encoded. A folder's URL ends in a slash.
pub fn file_url(path: &Path) -> Result<String> {
    let url = NSURL::from_file_path(path).and_then(|url| url.absoluteString());
    url.map(|url| url.to_string()).with_context(|| format!("{} is not a valid path", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_found_in_prose_without_email_addresses() -> Result<()> {
        let text = "See https://example.com/a?b=1, www.apple.com and me@example.com.";
        let found = links(text)?;
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0], "https://example.com/a?b=1");
        // macOS picks the scheme of a bare address, and the choice differs between versions.
        assert!(found[1].ends_with("://www.apple.com"), "{found:?}");
        assert!(links("nothing here")?.is_empty());
        Ok(())
    }

    #[test]
    fn file_urls_are_encoded() -> Result<()> {
        assert_eq!(file_url(Path::new("/tmp/nitfix none/a#b.txt"))?, "file:///tmp/nitfix%20none/a%23b.txt");
        Ok(())
    }
}
