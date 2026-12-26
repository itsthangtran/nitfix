//! Alerts. The system shows them for us, so nothing here needs the main thread.

use crate::{log, main_thread, process::ScriptError};
use anyhow::{Result, anyhow};
use objc2::MainThreadMarker;
use objc2_app_kit::NSApplication;
use objc2_core_foundation::{
    CFDictionary, CFRetained, CFString, CFUserNotification, kCFUserNotificationAlertHeaderKey,
    kCFUserNotificationAlertMessageKey, kCFUserNotificationDefaultButtonTitleKey, kCFUserNotificationPlainAlertLevel,
};
use std::sync::{Mutex, PoisonError};

/// Messages of alerts the user has not closed yet.
static OPEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Open(String);

impl Open {
    fn new(message: &str) -> Self {
        OPEN.lock().unwrap_or_else(PoisonError::into_inner).push(message.to_owned());
        Self(message.to_owned())
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(at) = open.iter().position(|message| *message == self.0) {
            open.swap_remove(at);
        }
    }
}

/// The one way to tell the user that something failed. Returns at once. Shows nothing when the
/// user cancelled, or while an alert with the same message is open, such as one the feature
/// already showed or one from a hotkey pressed again.
pub fn failure(title: &str, error: &anyhow::Error) {
    let Some(message) = failure_text(error) else { return };
    let open = Open::new(&message);
    let waiting = show(title, &message).and_then(|dialog| {
        let dialog = unsafe { main_thread::AssertSend::new(dialog) };
        // The dialog closes when its object goes away, so a thread keeps it until the answer.
        std::thread::Builder::new().name("nitfix-alert".into()).spawn(move || {
            unsafe { dialog.get().receive_response(0.0, &mut 0) };
            drop(open);
        })?;
        Ok(())
    });
    if let Err(error) = waiting {
        log::error(format_args!("alert: {error}"));
    }
}

fn failure_text(error: &anyhow::Error) -> Option<String> {
    if error.chain().any(|cause| cause.downcast_ref() == Some(&ScriptError::Cancelled)) {
        return None;
    }
    let message = format!("{error:#}");
    let shown = OPEN.lock().unwrap_or_else(PoisonError::into_inner).contains(&message);
    (!shown).then_some(message)
}

fn show(title: &str, message: &str) -> Result<CFRetained<CFUserNotification>> {
    let keys = unsafe {
        [
            kCFUserNotificationAlertHeaderKey,
            kCFUserNotificationAlertMessageKey,
            kCFUserNotificationDefaultButtonTitleKey,
        ]
    };
    let keys: Vec<&CFString> = keys.into_iter().flatten().collect();
    let values = [title, message, "OK"].map(CFString::from_str);
    let content = CFDictionary::from_slices(&keys, &values.each_ref().map(|value| &**value));
    let mut error = 0;
    let level = kCFUserNotificationPlainAlertLevel;
    unsafe { CFUserNotification::new(None, 0.0, level, &mut error, Some(content.as_opaque())) }
        .ok_or_else(|| anyhow!("The dialog could not be shown ({error})"))
}

/// Brings this app's windows above the app in use. Main thread only.
#[allow(deprecated, reason = "the cooperative replacement does not bring a background app forward")]
pub(crate) fn come_forward() {
    if let Some(main) = MainThreadMarker::new() {
        NSApplication::sharedApplication(main).activateIgnoringOtherApps(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failures_the_user_already_knows_about_stay_quiet() {
        let error = anyhow!("disk is full").context("Copying");
        assert_eq!(failure_text(&error).as_deref(), Some("Copying: disk is full"));
        let open = (Open::new("Copying: disk is full"), Open::new("Copying: disk is full"));
        drop(open.0);
        assert_eq!(failure_text(&error), None);
        drop(open.1);
        assert!(failure_text(&error).is_some());
        assert_eq!(failure_text(&anyhow::Error::from(ScriptError::Cancelled).context("Asking")), None);
    }
}
