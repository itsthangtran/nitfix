//! Text and codes from a part of the screen.

use anyhow::{Context, Result, bail};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output};
use nitfix_platform::{log, ocr, pasteboard, process, result_panel, vision};
use std::{
    fs,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::Duration,
};

const TOOL: &str = "/usr/sbin/screencapture";
/// How long the user may take to drag a region.
const PATIENCE: Duration = Duration::from_secs(300);
const SLOW: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug)]
pub enum Job {
    Text,
    Codes,
}

pub struct Capture(pub Job);

impl Feature for Capture {
    fn id(&self) -> FeatureId {
        match self.0 {
            Job::Text => FeatureId::CaptureText,
            Job::Codes => FeatureId::ScanCodeScreen,
        }
    }

    fn run(&mut self, _: &Invocation, _: &dyn Host) -> Result<Output> {
        let job = self.0;
        let turn = Turn::take().context("A region is already being selected")?;
        thread::Builder::new().name("nitfix-capture".into()).spawn(move || {
            if let Err(error) = perform(job, turn) {
                log::error(format_args!("{job:?} capture failed: {error:#}"));
                result_panel::show_message("exclamationmark.triangle", &format!("{error:#}"));
            }
        })?;
        Ok(Output::default())
    }
}

static SELECTING: AtomicBool = AtomicBool::new(false);

/// Held while the user selects a region, so two selections cannot overlap.
struct Turn;

impl Turn {
    fn take() -> Option<Self> {
        (!SELECTING.swap(true, Ordering::AcqRel)).then_some(Self)
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        SELECTING.store(false, Ordering::Release);
    }
}

fn perform(job: Job, turn: Turn) -> Result<()> {
    let Some(picture) = region(turn)? else { return Ok(()) };
    match job {
        Job::Text => {
            pasteboard::set_text(&recognize(&picture)?)?;
            result_panel::show_message("text.viewfinder", "Copied text");
        }
        Job::Codes => {
            let codes = vision::barcodes_in(&picture)?;
            if codes.is_empty() {
                bail!("No code found");
            }
            pasteboard::set_text(&codes.join("\n"))?;
            let message =
                if codes.len() == 1 { "Copied code".to_owned() } else { format!("Copied {} codes", codes.len()) };
            result_panel::show_message("qrcode.viewfinder", &message);
        }
    }
    Ok(())
}

/// Lets the user drag a region with the system's own crosshair. `None` after Escape.
fn region(turn: Turn) -> Result<Option<Vec<u8>>> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let name = format!("nitfix-region-{}-{}.png", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
    let file = std::env::temp_dir().join(name);
    let args = ["-i", "-s", "-x", "-t", "png"].map(AsRef::as_ref);
    let args: Vec<&std::ffi::OsStr> = args.into_iter().chain([file.as_os_str()]).collect();
    let done = process::output(TOOL, &args, PATIENCE);
    drop(turn);
    let picture = fs::read(&file);
    let _ = fs::remove_file(&file);
    if done?.stderr.contains("could not create image") {
        bail!("The screen could not be captured");
    }
    Ok(picture.ok().filter(|bytes| !bytes.is_empty()))
}

fn recognize(picture: &[u8]) -> Result<String> {
    let (finished, slow) = mpsc::channel::<()>();
    let text = thread::scope(|scope| {
        // macOS loads its models for a minute the first time.
        scope.spawn(move || {
            if slow.recv_timeout(SLOW) == Err(RecvTimeoutError::Timeout) {
                result_panel::show_message("text.viewfinder", "Reading the text…");
            }
        });
        let text = ocr::text(picture);
        drop(finished);
        text
    })?;
    if text.trim().is_empty() { bail!("No text found") } else { Ok(text) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_region_is_selected_at_a_time() {
        let first = Turn::take().expect("free");
        assert!(Turn::take().is_none());
        drop(first);
        assert!(Turn::take().is_some());
    }
}
