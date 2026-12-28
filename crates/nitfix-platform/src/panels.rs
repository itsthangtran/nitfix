//! Alerts. The system shows them for us, so nothing here needs the main thread.

use crate::{log, main_thread, process::ScriptError};
use anyhow::{Result, anyhow};
use objc2_core_foundation::{
    CFDictionary, CFRetained, CFString, CFType, CFURL, CFUserNotification, kCFUserNotificationAlertHeaderKey,
    kCFUserNotificationAlertMessageKey, kCFUserNotificationDefaultButtonTitleKey, kCFUserNotificationIconURLKey,
    kCFUserNotificationPlainAlertLevel,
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
        // SAFETY: We hold the only reference. It moves to the one thread that waits for the answer and
        // releases it, so two threads never use it at the same time.
        let dialog = unsafe { main_thread::AssertSend::new(dialog) };
        // The dialog closes when its object goes away, so a thread keeps it until the answer.
        std::thread::Builder::new().name("nitfix-alert".into()).spawn(move || {
            // SAFETY: The thread owns the dialog during the call, and the flags go to a temporary that
            // lives as long.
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
    // SAFETY: Constants that CoreFoundation sets before our code runs and never changes.
    let mut content: Vec<(Option<&CFString>, CFRetained<CFType>)> = unsafe {
        vec![
            (kCFUserNotificationAlertHeaderKey, CFString::from_str(title).into()),
            (kCFUserNotificationAlertMessageKey, CFString::from_str(message).into()),
            (kCFUserNotificationDefaultButtonTitleKey, CFString::from_str("OK").into()),
        ]
    };
    // Without it the system shows a placeholder.
    if let Some(icon) = icon() {
        // SAFETY: A constant that CoreFoundation sets before our code runs and never changes.
        content.push((unsafe { kCFUserNotificationIconURLKey }, icon.into()));
    }
    let keys: Vec<&CFString> = content.iter().filter_map(|(key, _)| *key).collect();
    let values: Vec<&CFType> = content.iter().map(|(_, value)| &**value).collect();
    let content = CFDictionary::from_slices(&keys, &values);
    let mut error = 0;
    let level = kCFUserNotificationPlainAlertLevel;
    // SAFETY: The keys are the strings that CFUserNotification.h names, with the text or URL that each
    // one needs. `error` is a local `SInt32` that the call fills.
    unsafe { CFUserNotification::new(None, 0.0, level, &mut error, Some(content.as_opaque())) }
        .ok_or_else(|| anyhow!("The dialog could not be shown ({error})"))
}

fn icon() -> Option<CFRetained<CFURL>> {
    let path = std::env::current_exe().ok()?.parent()?.parent()?.join("Resources/AppIcon.icns");
    CFURL::from_file_path(path)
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
