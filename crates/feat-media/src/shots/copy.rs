//! Copies each new screenshot as a file and as an image.

use super::intake::Intake;
use anyhow::{Context, Result};
use nitfix_core::{Feature, FeatureId, Host};
use nitfix_platform::{log, ocr, pasteboard};
use std::{
    ffi::OsStr,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

struct Copied {
    path: PathBuf,
    count: i64,
}

/// What this app copied last, so a rename right after can fix the copied file address.
static LAST: Mutex<Option<Copied>> = Mutex::new(None);

#[derive(Default)]
pub struct Copy {
    intake: Option<Intake>,
}

impl Feature for Copy {
    fn id(&self) -> FeatureId {
        FeatureId::ScreenshotCopy
    }

    fn enable(&mut self, _: &dyn Host) -> Result<()> {
        self.intake = Some(Intake::start(|shot, _| {
            copy(&shot.path)
                .inspect_err(|error| log::error(format_args!("copying the screenshot failed: {error:#}")))
                .is_ok()
        })?);
        Ok(())
    }

    fn disable(&mut self, _: &dyn Host) -> Result<()> {
        self.intake = None;
        Ok(())
    }
}

fn copy(path: &Path) -> Result<()> {
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    let bytes = fs::read(path)?;
    let is_png = path.extension().and_then(OsStr::to_str).is_some_and(|ending| ending.eq_ignore_ascii_case("png"));
    let png = if is_png { bytes } else { ocr::to_png(&bytes).context("The image cannot be read")? };
    pasteboard::set_data(&[("public.file-url", file_url(path).as_bytes()), ("public.png", &png)])?;
    *last = Some(Copied { path: path.to_owned(), count: pasteboard::change_count() });
    Ok(())
}

/// Copies again under the new name, but only while the clipboard still holds that screenshot.
pub fn renamed(from: &Path, to: &Path) {
    let current = {
        let last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
        last.as_ref().is_some_and(|last| last.path == from && last.count == pasteboard::change_count())
    };
    if current && let Err(error) = copy(to) {
        log::error(format_args!("copying the renamed screenshot failed: {error:#}"));
    }
}

fn file_url(path: &Path) -> String {
    let mut url = String::from("file://");
    for byte in path.as_os_str().as_encoded_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(byte) {
            url.push(char::from(*byte));
        } else {
            let _ = write!(url, "%{byte:02X}");
        }
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_addresses_are_escaped() {
        assert_eq!(file_url(Path::new("/a b/ế#1%.png")), "file:///a%20b/%E1%BA%BF%231%25.png");
    }
}
