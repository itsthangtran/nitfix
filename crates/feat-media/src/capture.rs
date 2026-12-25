//! Text and codes from a part of the screen or from the clipboard.

use crate::{jobs, options};
use anyhow::{Context, Result, anyhow, bail};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output, settings::OptionSpec};
use nitfix_platform::{ai, log, ocr, pasteboard, process, result_panel, vision};
use serde::Deserialize;
use serde_json::json;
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
const TRANSLATE_TIMEOUT: Duration = Duration::from_secs(60);
const SLOW: Duration = Duration::from_secs(1);
const PICTURES: [&str; 6] =
    ["public.png", "public.tiff", "public.jpeg", "public.heic", "com.compuserve.gif", "org.webmproject.webp"];

/// Languages macOS translates to. `system` is the first language of the user.
const LANGUAGES: [(&str, &str); 22] = [
    ("system", "My language"),
    ("ar", "Arabic"),
    ("zh-Hans", "Chinese (Simplified)"),
    ("zh-Hant", "Chinese (Traditional)"),
    ("nl", "Dutch"),
    ("en-US", "English (US)"),
    ("en-GB", "English (UK)"),
    ("fr", "French"),
    ("de", "German"),
    ("hi", "Hindi"),
    ("id", "Indonesian"),
    ("it", "Italian"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("pl", "Polish"),
    ("pt-BR", "Portuguese (Brazil)"),
    ("ru", "Russian"),
    ("es", "Spanish"),
    ("th", "Thai"),
    ("tr", "Turkish"),
    ("uk", "Ukrainian"),
    ("vi", "Vietnamese"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    Text,
    Translate,
    ScreenCodes,
    ClipboardCodes,
}

pub struct Capture(pub Job);

impl Feature for Capture {
    fn id(&self) -> FeatureId {
        match self.0 {
            Job::Text => FeatureId::CaptureText,
            Job::Translate => FeatureId::CaptureTranslate,
            Job::ScreenCodes => FeatureId::ScanCodeScreen,
            Job::ClipboardCodes => FeatureId::ScanCodeClipboard,
        }
    }

    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        if let Some(answer) = jobs::poll(&invocation.args) {
            return answer;
        }
        let job = self.0;
        let turn = match job {
            Job::ClipboardCodes => None,
            _ => Some(Turn::take().context("A region is already being selected")?),
        };
        let saved = host.options(self.id());
        let language = options::text(&saved, "target-language", "system").to_owned();
        let ticket = jobs::Ticket::open(&invocation.args);
        thread::Builder::new().name("nitfix-capture".into()).spawn(move || {
            let answer = perform(job, turn, &language);
            if let Err(error) = &answer
                && !error.is::<Cancelled>()
            {
                log::error(format_args!("{job:?} capture failed: {error:#}"));
                result_panel::show_message("exclamationmark.triangle", &format!("{error:#}"));
            }
            ticket.close(answer);
        })?;
        Ok(Output::default())
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        match self.0 {
            Job::Translate => vec![options::choice("target-language", "Translate to", "system", &LANGUAGES)],
            _ => Vec::new(),
        }
    }
}

#[derive(Debug)]
struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("Cancelled")
    }
}

impl std::error::Error for Cancelled {}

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

fn perform(job: Job, turn: Option<Turn>, language: &str) -> Result<String> {
    let picture = match turn {
        Some(turn) => region(turn)?,
        None => clipboard_picture()?,
    };
    match job {
        Job::Text => {
            let text = recognize(&picture)?;
            pasteboard::set_text(&text)?;
            result_panel::show_message("text.viewfinder", "Copied text");
            Ok(text)
        }
        Job::Translate => translate(&recognize(&picture)?, language),
        Job::ScreenCodes | Job::ClipboardCodes => {
            let codes = vision::barcodes_in(&picture)?;
            if codes.is_empty() {
                bail!("No code found");
            }
            let text = codes.join("\n");
            pasteboard::set_text(&text)?;
            let message =
                if codes.len() == 1 { "Copied code".to_owned() } else { format!("Copied {} codes", codes.len()) };
            result_panel::show_message("qrcode.viewfinder", &message);
            Ok(text)
        }
    }
}

/// Lets the user drag a region with the system's own crosshair.
fn region(turn: Turn) -> Result<Vec<u8>> {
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
    // Escape leaves no file.
    picture.ok().filter(|bytes| !bytes.is_empty()).ok_or_else(|| Cancelled.into())
}

fn clipboard_picture() -> Result<Vec<u8>> {
    let types = pasteboard::types();
    let kind = PICTURES.iter().find(|kind| types.iter().any(|known| known == *kind));
    if let Some(bytes) = kind.and_then(|kind| pasteboard::data(kind)) {
        return Ok(bytes);
    }
    let file = pasteboard::paths().into_iter().find(|path| crate::shots::is_picture(path));
    fs::read(file.context("The clipboard has no image")?).context("The copied image could not be read")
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
    if text.trim().is_empty() { Err(anyhow!("No text found")) } else { Ok(text) }
}

#[derive(Deserialize)]
struct Translation {
    text: String,
    source: String,
    target: String,
}

fn request_translation(text: &str, target: &str) -> Result<Translation> {
    let answer = ai::request(&json!({ "op": "translate", "text": text, "target": target }), TRANSLATE_TIMEOUT)?;
    serde_json::from_value(answer).context("The Apple Intelligence helper gave no translation")
}

fn translate(text: &str, language: &str) -> Result<String> {
    let target = match language {
        "system" => ocr::preferred_languages().into_iter().next().unwrap_or_else(|| "en-US".into()),
        other => other.to_owned(),
    };
    result_panel::show_text("Translation", "Translating…", "", false);
    match request_translation(text, &target) {
        Ok(done) => {
            result_panel::show_text(
                "Translation",
                &done.text,
                &format!("{} to {}", language_name(&done.source), language_name(&done.target)),
                true,
            );
            Ok(done.text)
        }
        Err(error) => {
            result_panel::close_text();
            Err(error)
        }
    }
}

/// Falls back to the base language, then to the code itself.
fn language_name(code: &str) -> &str {
    let base = code.split('-').next().unwrap_or(code);
    let known = |wanted: &str| LANGUAGES.iter().find(|(id, _)| *id == wanted).map(|(_, name)| *name);
    known(code).or_else(|| known(base)).or_else(|| (base == "en").then_some("English")).unwrap_or(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_are_shown_by_name() {
        let names = ["vi", "en", "en-GB", "de-AT", "tlh"].map(language_name);
        assert_eq!(names, ["Vietnamese", "English", "English (UK)", "German", "tlh"]);
    }

    #[test]
    fn only_one_region_is_selected_at_a_time() {
        let first = Turn::take().expect("free");
        assert!(Turn::take().is_none());
        drop(first);
        assert!(Turn::take().is_some());
    }
}
